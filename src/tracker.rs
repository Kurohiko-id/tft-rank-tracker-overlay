// Konfigurasi + data: rank dan placement dari Riot API, ditambah hasil game terakhir dari file TFT di PC ini.
use crate::riot;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const RANKED: i64 = 1100;
const NORMAL: i64 = 1090;
// Game dari file yang tidak kunjung muncul di Riot API (mis. dari server PBE) dibuang setelah ini.
const LOCAL_MS: i64 = 30 * 60 * 1000;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub riot_id: String,
    pub api_key: String,
    pub theme: String, // design untuk link lama tanpa ?theme=
    pub puuid: String,
    pub cluster: String,
    pub platform: String,
    pub local_file: bool,
    pub ranked_only: bool,
    pub lang: String, // "en" atau "id"
}
impl Default for Config {
    fn default() -> Self {
        Config { riot_id: String::new(), api_key: String::new(), theme: String::new(), puuid: String::new(),
            cluster: String::new(), platform: String::new(), local_file: true, ranked_only: true, lang: String::new() }
    }
}

pub fn app_dir() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("TFT Rank Tracker")
}
// Folder ini sama di semua PC; hanya nama usernya yang beda, dan itu diisi Windows lewat LOCALAPPDATA.
pub fn eog_file() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"TFT\Saved\Logs\TFTEoGStats.json")
}
fn now_ms() -> i64 { ms(SystemTime::now()) }
fn ms(t: SystemTime) -> i64 { t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }

impl Config {
    pub fn load() -> Config {
        let mut c = Self::read();
        if c.lang != "en" && c.lang != "id" {
            // bahasa yang dipilih di installer; tanpa itu Inggris
            c.lang = std::fs::read_to_string(app_dir().join("install-lang.txt")).ok().filter(|l| l.trim() == "id").map_or("en", |_| "id").into();
        }
        c
    }
    fn read() -> Config {
        let path = app_dir().join("config.json");
        let Ok(bytes) = std::fs::read(&path) else { return Config::default() };
        serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            let _ = std::fs::rename(&path, app_dir().join("config-rusak.json"));
            Config::default()
        })
    }
    pub fn save(&self) {
        let dir = app_dir();
        let _ = std::fs::create_dir_all(&dir);
        let tmp = dir.join("config.json.tmp");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(tmp, dir.join("config.json"));
        }
    }
    pub fn ready(&self) -> bool { !self.riot_id.is_empty() && !self.api_key.is_empty() }
    // PUUID dienkripsi per aplikasi Riot: ganti key / Riot ID = cari ulang
    pub fn reset_account(&mut self) { self.puuid.clear(); self.cluster.clear(); self.platform.clear() }
}

// "SG2_123" -> 123
fn game_id(id: &str) -> i64 { id.rsplit('_').next().and_then(|n| n.parse().ok()).unwrap_or(0) }

#[derive(Clone, Copy, Debug, PartialEq)]
struct Game { set: i64, at: i64, place: i64, ranked: bool, api: bool }

// Match Riot API; None untuk mode selain TFT biasa (Tocker's Trials, Double Up).
fn from_match(m: &Value, puuid: &str) -> Option<Game> {
    let info = &m["info"];
    if info["tft_game_type"].as_str().is_some_and(|t| !t.is_empty() && t != "standard") { return None }
    let me = info["participants"].as_array()?.iter().find(|p| p["puuid"] == puuid)?;
    let place = me["placement"].as_i64().filter(|p| (1..=8).contains(p))?;
    let queue = info["queue_id"].as_i64().or(info["queueId"].as_i64());
    Some(Game { set: info["tft_set_number"].as_i64().unwrap_or(0), at: info["game_datetime"].as_i64().unwrap_or(0),
        place, ranked: queue == Some(RANKED), api: true })
}

// TFTEoGStats.json -> (game id, hasil). PUUID di file beda enkripsi dengan API, jadi dicocokkan lewat Riot ID.
fn from_file(e: &Value, riot_id: &str, at: i64) -> Option<(i64, Game)> {
    let id = e["gameId"].as_i64().filter(|&i| i > 0)?;
    let queue = e["queueId"].as_i64().filter(|q| [RANKED, NORMAL].contains(q))?;
    let players = e["statsBlock"]["players"].as_array()?;
    let same = |a: &Value, b: &str| a.as_str().is_some_and(|a| a.trim().to_lowercase() == b.trim().to_lowercase());
    let (name, tag) = riot_id.split_once('#')?;
    let me = players.iter().find(|p| same(&p["riotIdGameName"], name) && same(&p["riotIdTagLine"], tag))?;
    let place = me["ffaStanding"].as_i64().filter(|p| (1..=8).contains(p))?;
    // File bisa ditulis di tengah game dengan peringkat sementara: final hanya kalau aku kalah atau tinggal aku.
    let alive = |p: &Value| p["health"].as_f64().unwrap_or(0.0) > 0.0;
    if alive(me) && players.iter().filter(|p| alive(p)).count() > 1 { return None }
    let core = e["statsBlock"]["setCoreName"].as_str().unwrap_or("");
    let set = core.split("Set").nth(1)?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
    Some((id, Game { set, at, place, ranked: queue == RANKED, api: false }))
}

// 10 placement terbaru di set terbaru, terbaru dulu
fn last_places(mut games: Vec<Game>, ranked_only: bool) -> Vec<i64> {
    let set = games.iter().map(|g| g.set).max().unwrap_or(0);
    games.retain(|g| g.set == set && (g.ranked || !ranked_only));
    games.sort_by_key(|g| std::cmp::Reverse(g.at));
    games.iter().take(10).map(|g| g.place).collect()
}

#[derive(Default)]
pub struct Tracker {
    seen: HashMap<i64, Option<Game>>, // match tidak berubah: cukup diambil sekali. None = mode lain
    rank: Option<Value>,              // None = belum pernah sinkron
    file: Option<SystemTime>,         // versi file yang sudah dibaca
}

#[derive(Clone, Default)]
pub struct Stats {
    pub name: String,
    pub tag: String,
    pub places: Vec<i64>,
    pub rank: Value, // { tier, division, lp, wins, losses } atau null
}

impl Stats {
    pub fn avg(&self) -> Option<f64> {
        (!self.places.is_empty()).then(|| self.places.iter().sum::<i64>() as f64 / self.places.len() as f64)
    }
    pub fn json(&self, theme: &str) -> Value {
        json!({ "theme": theme, "lang": crate::tr("en", "id"), "name": self.name, "tag": self.tag, "places": self.places, "avg": self.avg(), "rank": self.rank })
    }
}

impl Tracker {
    // None sebelum sinkron pertama: satu game dari file saja bukan "10 game terakhir"
    pub fn stats(&self, cfg: &Config) -> Option<Stats> {
        let (name, tag) = cfg.riot_id.split_once('#').unwrap_or((&cfg.riot_id, ""));
        let games = self.seen.values().flatten().filter(|g| g.api || cfg.local_file).copied().collect();
        Some(Stats { name: name.into(), tag: tag.into(), places: last_places(games, cfg.ranked_only), rank: self.rank.clone()? })
    }

    // Ada game dari file yang belum muncul di Riot API: sinkron lebih sering, LP-nya juga baru berubah
    pub fn pending(&self) -> bool { self.seen.values().flatten().any(|g| !g.api) }

    // true = ada game baru dari file
    pub fn read_file(&mut self, cfg: &Config) -> bool {
        if !cfg.local_file {
            self.seen.retain(|_, g| g.is_none_or(|g| g.api));
            self.file = None;
            return false;
        }
        let path = eog_file();
        let Ok(meta) = std::fs::metadata(&path) else { return false };
        let Ok(time) = meta.modified() else { return false };
        let age = now_ms() - ms(time);
        // < 1 detik: TFT mungkin masih menulis, coba lagi di putaran berikutnya
        if self.file == Some(time) || (0..1000).contains(&age) { return false }
        self.file = Some(time);
        if age > LOCAL_MS || meta.len() > 5_000_000 { return false }
        let Some(eog) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return false };
        let Some((id, game)) = from_file(&eog, &cfg.riot_id, ms(time)) else { return false };
        if self.seen.contains_key(&id) { return false }
        self.seen.insert(id, Some(game));
        true
    }

    // Mengisi puuid/cluster/platform di cfg sekali saja, lalu mengambil rank + match baru.
    pub fn sync(&mut self, cfg: &mut Config) -> riot::R<()> {
        let key = cfg.api_key.clone();
        if cfg.puuid.is_empty() {
            let acc = riot::account(&key, &cfg.riot_id)?;
            cfg.puuid = acc["puuid"].as_str().unwrap_or("").into();
            // pakai ejaan Riot sendiri
            cfg.riot_id = format!("{}#{}", acc["gameName"].as_str().unwrap_or(""), acc["tagLine"].as_str().unwrap_or(""));
        }
        let puuid = cfg.puuid.clone();
        if cfg.cluster.is_empty() { cfg.cluster = riot::find_cluster(&key, &puuid)?.unwrap_or_default() }
        if cfg.platform.is_empty() { cfg.platform = riot::platform(&key, &puuid)? }
        let rank = riot::rank(&key, &cfg.platform, &puuid)?;
        if !cfg.cluster.is_empty() {
            // Dari yang terbaru, berhenti begitu 10 game terhitung atau masuk set lama. Paling banyak 30 detail
            // per sinkron supaya di bawah batas development key (100 request / 2 menit).
            let (mut fetched, mut counted, mut set) = (0, 0, 0);
            for id in riot::match_ids(&key, &cfg.cluster, &puuid)? {
                let n = game_id(&id);
                if !self.seen.get(&n).is_some_and(|g| g.is_none_or(|g| g.api)) {
                    if fetched == 30 { break }
                    fetched += 1;
                    let game = match riot::match_detail(&key, &cfg.cluster, &id) {
                        Ok(m) => from_match(&m, &puuid),
                        Err(e) if e.status == 404 => continue, // belum siap di sisi Riot
                        Err(e) => return Err(e),
                    };
                    self.seen.insert(n, game);
                }
                if let Some(Some(g)) = self.seen.get(&n) {
                    if g.set < set { break }
                    set = g.set;
                    if g.ranked || !cfg.ranked_only { counted += 1 }
                    if counted == 10 { break }
                }
            }
        }
        let limit = now_ms() - LOCAL_MS;
        self.seen.retain(|_, g| g.is_none_or(|g| g.api || g.at > limit));
        self.rank = Some(rank);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(kind: &str, queue: i64, place: i64) -> Value {
        json!({ "info": { "tft_game_type": kind, "queue_id": queue, "tft_set_number": 19, "game_datetime": 5,
            "participants": [{ "puuid": "me", "placement": place }] } })
    }
    fn eog(place: i64, hp: [i64; 2], queue: i64) -> Value {
        json!({ "gameId": 7, "queueId": queue, "statsBlock": { "setCoreName": "TFTSet19", "players": [
            { "riotIdGameName": "Lain", "riotIdTagLine": "SG2", "ffaStanding": 1, "health": hp[0] },
            { "riotIdGameName": "Kurohiko.id", "riotIdTagLine": "Yutub", "ffaStanding": place, "health": hp[1] }] } })
    }

    #[test]
    fn match_api() {
        let g = from_match(&m("standard", RANKED, 2), "me").unwrap();
        assert_eq!((g.set, g.place, g.ranked), (19, 2, true));
        assert!(!from_match(&m("standard", NORMAL, 2), "me").unwrap().ranked);
        assert_eq!(from_match(&m("pve", 1, 1), "me"), None, "Tocker tidak dihitung");
        assert_eq!(from_match(&m("standard", RANKED, 2), "orang-lain"), None);
        assert_eq!(game_id("SG2_123"), 123);
    }

    #[test]
    fn file_lokal() {
        let f = |e: &Value, id: &str| from_file(e, id, 9).map(|(i, g)| (i, g.place, g.ranked));
        assert_eq!(f(&eog(4, [10, -2], RANKED), "kurohiko.id#yutub"), Some((7, 4, true)), "besar kecil huruf diabaikan");
        assert_eq!(f(&eog(4, [10, -2], NORMAL), "Kurohiko.id#Yutub"), Some((7, 4, false)));
        assert_eq!(f(&eog(4, [10, -2], RANKED), "Kurohiko.id#SG2"), None, "tag beda = orang lain");
        assert_eq!(f(&eog(2, [10, 20], RANKED), "Kurohiko.id#Yutub"), None, "masih main = sementara");
        assert_eq!(f(&eog(1, [-1, 20], RANKED), "Kurohiko.id#Yutub"), Some((7, 1, true)), "tinggal aku = juara");
        assert_eq!(f(&eog(-1, [10, -2], RANKED), "Kurohiko.id#Yutub"), None);
        assert_eq!(f(&eog(4, [10, -2], 1160), "Kurohiko.id#Yutub"), None, "Double Up");
        assert_eq!(f(&json!({}), "Kurohiko.id#Yutub"), None);
    }

    #[test]
    fn urutan_dan_saklar() {
        let g = |at, place, ranked, api| Game { set: 19, at, place, ranked, api };
        let mut t = Tracker { rank: Some(Value::Null), ..Default::default() };
        for i in 1..=12 { t.seen.insert(i, Some(g(i, (i % 8) + 1, i != 11, true))); }
        t.seen.insert(50, Some(Game { set: 18, ..g(99, 1, true, true) }));
        t.seen.insert(51, Some(g(98, 8, true, false)));
        let mut cfg = Config::default();
        let p = t.stats(&cfg).unwrap().places;
        assert_eq!((p.len(), &p[..3]), (10, &[8, 5, 3][..]), "file dulu, lalu i=12, i=11 (Normal) dilewati, set lama dibuang");
        cfg.ranked_only = false;
        assert_eq!(t.stats(&cfg).unwrap().places[..3], [8, 5, 4]);
        cfg.local_file = false;
        assert_eq!(t.stats(&cfg).unwrap().places[..2], [5, 4]);
        assert!(t.pending() && !t.read_file(&cfg) && !t.pending(), "saklar mati = game dari file dibuang");
        assert!(Tracker::default().stats(&cfg).is_none());
        let c: Config = serde_json::from_str(r#"{"riotId":"a#b"}"#).unwrap();
        assert!(c.local_file && c.ranked_only, "config lama: dua saklar nyala");
    }
}
