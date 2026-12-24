// Riot API: Riot ID -> PUUID -> region -> match TFT terbaru.
// Key hanya dikirim ke *.api.riotgames.com, di header X-Riot-Token.
use serde_json::{json, Value};
use std::time::Duration;

const CLUSTERS: [&str; 4] = ["sea", "asia", "americas", "europe"];

#[derive(Debug)]
pub struct RiotError { pub status: u16, pub message: String }
pub type R<T> = Result<T, RiotError>;

// Pesan per status; key sendiri tidak pernah masuk pesan error. status 0 = jaringan/parse.
fn explain(status: u16) -> String {
    match status {
        401 | 403 => crate::tr("Riot rejected the API key. Add a new one in Settings.", "API key ditolak Riot. Isi key baru di Pengaturan.").into(),
        404 => crate::tr("Not found. Check your Riot ID (Name#TAG).", "Tidak ditemukan. Cek Riot ID (Nama#Tag).").into(),
        429 => crate::tr("Riot request limit reached. Trying again soon.", "Kena batas request Riot. Dicoba lagi nanti.").into(),
        0 => crate::tr("Cannot reach the Riot API.", "Tidak bisa menghubungi Riot API.").into(),
        s => format!("Riot API error {s}."),
    }
}
fn fail(status: u16) -> RiotError { RiotError { status, message: explain(status) } }

fn get(key: &str, cluster: &str, path: &str) -> R<Value> {
    let res = ureq::get(&format!("https://{cluster}.api.riotgames.com{path}"))
        .set("X-Riot-Token", key).timeout(Duration::from_secs(20)).call();
    match res {
        Ok(r) => r.into_json().map_err(|_| fail(0)),
        Err(ureq::Error::Status(code, _)) => Err(fail(code)),
        Err(_) => Err(fail(0)),
    }
}

// encodeURIComponent
fn enc(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

pub fn account(key: &str, riot_id: &str) -> R<Value> {
    let mut p = riot_id.split('#');
    let (name, tag) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
    if name.is_empty() || tag.is_empty() { return Err(RiotError { status: 400, message: crate::tr("Your Riot ID must look like Name#TAG.", "Riot ID harus berbentuk Nama#Tag.").into() }) }
    // account-v1 menjawab di cluster mana pun
    get(key, "asia", &format!("/riot/account/v1/accounts/by-riot-id/{}/{}", enc(name), enc(tag)))
}

// Cluster yang menyimpan match TFT pemain ini: yang pertama mengembalikan id match.
pub fn find_cluster(key: &str, puuid: &str) -> R<Option<String>> {
    for c in CLUSTERS {
        match get(key, c, &format!("/tft/match/v1/matches/by-puuid/{puuid}/ids?count=1")) {
            Ok(Value::Array(ids)) if !ids.is_empty() => return Ok(Some(c.into())),
            Err(e) if e.status == 401 || e.status == 403 => return Err(e),
            _ => {}
        }
    }
    Ok(None)
}

// Id match terbaru, terbaru dulu.
pub fn match_ids(key: &str, cluster: &str, puuid: &str) -> R<Vec<String>> {
    let ids = get(key, cluster, &format!("/tft/match/v1/matches/by-puuid/{puuid}/ids?count=50"))?;
    Ok(ids.as_array().into_iter().flatten().filter_map(|i| i.as_str().map(String::from)).collect())
}
pub fn match_detail(key: &str, cluster: &str, id: &str) -> R<Value> { get(key, cluster, &format!("/tft/match/v1/matches/{id}")) }

// Shard platform untuk data league ("sg2", "kr", "euw1"...).
pub fn platform(key: &str, puuid: &str) -> R<String> {
    let v = get(key, "asia", &format!("/riot/account/v1/region/by-game/tft/by-puuid/{puuid}"))?;
    Ok(v["region"].as_str().unwrap_or("").to_string())
}

// Entri ranked TFT, atau null (unranked / belum placement set ini).
pub fn rank(key: &str, plat: &str, puuid: &str) -> R<Value> {
    let entries = get(key, plat, &format!("/tft/league/v1/by-puuid/{puuid}"))?;
    Ok(entries.as_array().into_iter().flatten().find(|x| x["queueType"] == "RANKED_TFT").map_or(Value::Null, |e| json!({
        "tier": e["tier"], "division": e["rank"], "lp": e["leaguePoints"], "wins": e["wins"], "losses": e["losses"],
    })))
}
