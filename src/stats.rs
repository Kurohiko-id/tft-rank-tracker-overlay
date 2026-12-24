// Kuro Stats: angka anonim ke https://dash.kurohiko.id (jumlah install, fitur yang dipakai, OS). Tidak lebih.
// Yang dikirim: ID acak, versi, OS, arsitektur, bahasa sistem, nama fitur tetap, dan error (nama file, baris, dan teks tetap dari
// kode, tanpa folder). Tidak pernah: Riot ID, PUUID, API key, rank, hasil game, link, atau path. Nama event selalu teks tetap di kode, tidak pernah dibentuk dari
// input user. Hanya salinan yang dipasang installer mengirim. Semua kiriman jalan di thread sendiri; gagal berarti diam: tidak
// crash, tidak ada pesan ke user, jendela tidak tertahan.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APP: &str = "tft-rank-tracker"; // nama yang terdaftar di server; nama lain ditolak 400
const VERSION: &str = env!("CARGO_PKG_VERSION");
const ENDPOINT: &str = "https://dash.kurohiko.id/e";
const FILE: &str = "kuro-stats.json";
const TIMEOUT: Duration = Duration::from_secs(8);
const HOUR: Duration = Duration::from_secs(3600);
/// Laporan error per sesi.
const ERRORS: usize = 10;

/// Isi `kuro-stats.json` di folder data app.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct Saved {
    uid: String,
    installed: u8,
    ver: String,
    /// Hari UTC ping terakhir yang sampai.
    day: String,
    /// Hari UTC dedupe fitur, dan fitur yang sudah dikirim pada hari itu (tahan buka-tutup app).
    fday: String,
    sent: Vec<String>,
}

// ---------- bagian murni ----------

/// Tanggal UTC `YYYY-MM-DD` dari waktu unix.
fn day(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 16 byte acak jadi UUID v4.
fn uuid(mut b: [u8; 16]) -> String {
    b[6] = 0x40 | (b[6] & 0x0f);
    b[8] = 0x80 | (b[8] & 0x3f);
    let mut out = String::with_capacity(36);
    for (i, byte) in b.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Aturan server: `^[A-Za-z0-9-]{8,64}$`.
fn uid_ok(uid: &str) -> bool {
    (8..=64).contains(&uid.len()) && uid.bytes().all(|b| b == b'-' || b.is_ascii_alphanumeric())
}

fn os_name(build: u32) -> &'static str {
    if build >= 22_000 { "Windows 11" } else { "Windows 10" }
}

/// Nama yang dipakai server: x64, arm64, ia32.
fn arch_name(rust: &str) -> &str {
    match rust {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        other => other,
    }
}

/// Tag BCP 47 yang diterima server: akhiran sort (`de-DE_phoneb`) dibuang, maksimal 16 karakter.
fn tag(name: &str) -> String {
    name.split('_').next().unwrap_or_default().chars().take(16).collect()
}

/// Aturan server untuk nama event: `^[a-z][a-z0-9_.-]{0,31}$`.
fn event_ok(ev: &str) -> bool {
    let b = ev.as_bytes();
    (1..=32).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(c))
}

fn body(base: &Value, ev: &str, props: Option<Value>) -> Value {
    let mut b = base.clone();
    b["ev"] = ev.into();
    if let Some(p) = props {
        b["props"] = p;
    }
    b
}

/// Pertama jalan: `install`. Versi berubah: `update`. `update` yang gagal tidak menyimpan versi baru, jadi dikirim lagi
/// saat app dibuka berikutnya.
fn on_start(st: &mut Saved, ver: &str, send: &mut dyn FnMut(&str, Option<Value>) -> bool) {
    let mut ok = true;
    if st.installed == 0 {
        if send("install", None) {
            st.installed = 1;
        }
    } else if !st.ver.is_empty() && st.ver != ver {
        ok = send("update", Some(json!({ "from": st.ver })));
    }
    if ok {
        st.ver = ver.to_string();
    }
}

/// `ping` sekali per hari UTC; hari baru disimpan hanya kalau server menjawab 2xx. True = `st` berubah.
fn ping(st: &mut Saved, today: &str, send: &mut dyn FnMut(&str, Option<Value>) -> bool) -> bool {
    if st.day != today && send("ping", None) {
        st.day = today.to_string();
        return true;
    }
    false
}

/// True kalau `ev` belum dikirim hari ini. Ditandai sebelum jawaban datang: yang gagal tidak diulang di hari yang sama.
fn feature_due(st: &mut Saved, today: &str, ev: &str) -> bool {
    if st.fday != today {
        st.fday = today.to_string();
        st.sent.clear();
    }
    if st.sent.len() >= 64 || st.sent.iter().any(|s| s == ev) {
        return false;
    }
    st.sent.push(ev.to_string());
    true
}

// ---------- pembersihan error ----------

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_sep(c: char) -> bool {
    c == '\\' || c == '/'
}

/// Karakter yang boleh ada di nama folder: semua kecuali pemisah, baris baru, dan `" < > | ? * :`.
fn is_seg(c: char) -> bool {
    !(is_sep(c) || matches!(c, '\n' | '"' | '<' | '>' | '|' | '?' | '*' | ':'))
}

/// Dari `p`: rantai terpanjang `(pemisah nama*)*`, lalu mundur ke pemisah terakhir. Some(indeks setelah pemisah itu).
fn chain_end(s: &[char], p: usize) -> Option<usize> {
    let (mut j, mut last) = (p, None);
    while j < s.len() && is_sep(s[j]) {
        last = Some(j);
        j += 1;
        while j < s.len() && is_seg(s[j]) {
            j += 1;
        }
    }
    last.map(|k| k + 1)
}

/// Satu jalur yang dimulai di `i`; Some(akhir) kalau ada. Yang dianggap jalur:
/// awalan skema (`file:///C:`), drive (`C:`), atau garis miring yang tidak menempel ke kata sebelumnya.
fn dir_match(s: &[char], i: usize) -> Option<usize> {
    let prev = if i > 0 { Some(s[i - 1]) } else { None };
    if s[i].is_ascii_alphabetic() && !prev.is_some_and(is_word) {
        // skema: huruf, sampai 30 karakter [\w+.-], ':', sampai 3 '/', lalu drive 'C:' boleh ada
        let mut k = i + 1;
        while k < s.len() && k - i <= 30 && (is_word(s[k]) || matches!(s[k], '+' | '.' | '-')) {
            k += 1;
        }
        if k < s.len() && s[k] == ':' {
            let after = k + 1;
            let slashes = s[after..].iter().take(3).take_while(|&&c| c == '/').count();
            for n in (0..=slashes).rev() {
                let p = after + n;
                if p + 1 < s.len() && s[p].is_ascii_alphabetic() && s[p + 1] == ':' {
                    if let Some(e) = chain_end(s, p + 2) {
                        return Some(e);
                    }
                }
                if let Some(e) = chain_end(s, p) {
                    return Some(e);
                }
            }
        }
        // drive saja: 'C:'
        if i + 1 < s.len() && s[i + 1] == ':' {
            if let Some(e) = chain_end(s, i + 2) {
                return Some(e);
            }
        }
    }
    // garis miring di awal kata
    if !prev.is_some_and(|c| is_word(c) || c == '.' || c == '-') {
        return chain_end(s, i);
    }
    None
}

/// Buang semua folder dari teks, sisakan nama file dan baris (`main.rs:9:1`). Input dipotong 20.000 karakter dulu.
/// Garis miring di tengah kata (`frame 1/2`, `read/write`) dibiarkan.
fn strip_dirs(input: &str) -> String {
    let s: Vec<char> = input.chars().take(20_000).collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        match dir_match(&s, i) {
            Some(end) => i = end,
            None => {
                out.push(s[i]);
                i += 1;
            }
        }
    }
    out
}

/// Folder dibuang, lalu nama user Windows jadi `<user>`.
fn scrub_with(s: &str, user: &str) -> String {
    let t = strip_dirs(s);
    if user.is_empty() { t } else { t.replace(user, "<user>") }
}

fn scrub(s: &str) -> String {
    scrub_with(s, &std::env::var("USERNAME").unwrap_or_default())
}

/// `msg` maksimal 300 karakter; `stack` = baris ke-2 sampai ke-4, maksimal 600 karakter.
fn error_props(msg: &str, stack: &str) -> Value {
    let m = if msg.trim().is_empty() { "Error".to_string() } else { scrub(msg) };
    let st = scrub(stack).lines().skip(1).take(3).collect::<Vec<_>>().join("\n");
    json!({ "msg": m.chars().take(300).collect::<String>(), "stack": st.chars().take(600).collect::<String>() })
}

/// Isi laporan panic: nama file (tanpa folder) dan baris. Teks panic ikut hanya kalau teks tetap dari kode;
/// teks yang dibentuk saat jalan (`String`) bisa membawa data.
fn crash(at: Option<(&str, u32)>, text: Option<&'static str>) -> String {
    let mut msg = match at {
        Some((file, line)) => {
            let name = file.rsplit(['/', '\\']).next().unwrap_or_default();
            format!("panic at {name}:{line}")
        }
        None => String::from("panic"),
    };
    if let Some(t) = text {
        msg.push_str(": ");
        msg.push_str(t);
    }
    msg.chars().take(300).collect()
}

// ---------- sistem ----------

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// ID acak baru. `RandomState` mengambil kuncinya dari generator acak sistem.
fn fresh_uid() -> String {
    use std::hash::{BuildHasher, RandomState};
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&RandomState::new().hash_one(0u8).to_le_bytes());
    b[8..].copy_from_slice(&RandomState::new().hash_one(1u8).to_le_bytes());
    uuid(b)
}

/// Nomor build Windows, 0 kalau tidak diketahui.
fn build() -> u32 {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let name = wide("CurrentBuildNumber");
    let mut buf = [0u16; 16];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: kedua nama berakhir NUL dan hidup selama panggilan; `size` adalah ukuran `buf` dalam byte.
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
    };
    if rc != 0 {
        return 0;
    }
    String::from_utf16_lossy(&buf).trim_end_matches('\0').parse().unwrap_or(0)
}

/// Bahasa sistem, seperti `id-ID`.
fn locale() -> String {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    // SAFETY: `buf` memuat 85 unit (LOCALE_NAME_MAX_LENGTH) yang boleh ditulis panggilan ini.
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    // jumlahnya termasuk NUL; 0 = gagal
    let len = usize::try_from(n).unwrap_or(0).saturating_sub(1);
    tag(&String::from_utf16_lossy(buf.get(..len).unwrap_or_default()))
}

fn base(uid: &str) -> Value {
    json!({
        "app": APP,
        "uid": uid,
        "ver": VERSION,
        "os": os_name(build()),
        "arch": arch_name(std::env::consts::ARCH),
        "lang": locale(),
    })
}

/// Salinan yang dipasang installer punya pencopot (`unins000.exe`) di sebelah exe. Build cargo dan salinan yang
/// dijalankan dari folder lain bukan pemakaian user.
fn is_install_dir(dir: &Path) -> bool {
    dir.join("unins000.exe").is_file()
}

/// Debug dan tes tidak pernah mengirim ke server asli; tes boleh mengarahkannya ke server palsu lewat TFT_RANK_TRACKER_STATS_URL
/// (hanya build debug). Rilis hanya mengirim dari salinan yang dipasang installer.
fn enabled() -> bool {
    if cfg!(debug_assertions) {
        return std::env::var_os("TFT_RANK_TRACKER_STATS_URL").is_some_and(|v| !v.is_empty());
    }
    installed()
}

pub fn installed() -> bool {
    std::env::current_exe().ok().and_then(|p| p.parent().map(is_install_dir)).unwrap_or(false)
}

fn endpoint() -> String {
    if cfg!(debug_assertions) {
        if let Ok(u) = std::env::var("TFT_RANK_TRACKER_STATS_URL") {
            if !u.is_empty() {
                return u;
            }
        }
    }
    ENDPOINT.to_string()
}

fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    let res = fs::write(&tmp, data).and_then(|()| fs::rename(&tmp, path));
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// True = server menyimpannya (2xx). Gagal apa pun: diam.
fn post(url: &str, body: &Value, timeout: Duration) -> bool {
    ureq::post(url).timeout(timeout).send_json(body.clone()).is_ok()
}

// ---------- jalan ----------

static TX: OnceLock<Sender<String>> = OnceLock::new();
static BASE: OnceLock<(Value, String)> = OnceLock::new();
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Panic hook, dipasang paling awal di `main`: setiap panic dilaporkan (setelah `start` menyalakan pengiriman).
pub fn guard() {
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        old(info);
        let at = info.location().map(|l| (l.file(), l.line()));
        let msg = crash(at, info.payload().downcast_ref::<&'static str>().copied());
        error(&msg, "");
    }));
}

/// Laporan error: tiap pesan sekali, maksimal 10 per sesi. Dikirim dari thread baru; thread yang panic menunggu paling lama
/// 3 detik karena prosesnya langsung berhenti sesudah hook (panic = abort).
fn error(msg: &str, stack: &str) {
    let Some((base, url)) = BASE.get() else { return };
    let props = error_props(msg, stack);
    {
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let key = props["msg"].as_str().unwrap_or_default().to_string();
        if seen.len() >= ERRORS || seen.contains(&key) {
            return;
        }
        seen.push(key);
    }
    let (tx, rx) = mpsc::channel();
    let (base, url) = (base.clone(), url.clone());
    // Builder, bukan `spawn`: gagal bikin thread = tidak ada laporan, tidak pernah abort di dalam hook.
    let _ = thread::Builder::new().spawn(move || {
        post(&url, &body(&base, "error", Some(props)), TIMEOUT);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(3));
}

/// Catat satu fitur yang dipakai (nama tetap). Tidak menunggu apa pun; paling banyak sekali per hari per fitur.
pub fn track(ev: &'static str) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(ev.to_string());
    }
}

/// Dipanggil sekali, setelah cek instance tunggal (instance kedua yang langsung keluar tidak boleh mengirim apa pun).
/// Install atau update, lalu ping harian yang dicek tiap jam, dan fitur yang dicatat lewat `track`.
pub fn start(dir: PathBuf) {
    if !enabled() {
        return;
    }
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(FILE);
    let mut st: Saved = match fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).unwrap_or_default(),
        Err(e) if e.kind() == ErrorKind::NotFound => Saved::default(),
        // sekarang tidak terbaca: ID baru akan menghitung install ini dua kali
        Err(_) => return,
    };
    if !uid_ok(&st.uid) {
        st = Saved { uid: fresh_uid(), ..Saved::default() };
    }
    let (tx, rx) = mpsc::channel();
    if TX.set(tx).is_err() {
        return;
    }
    let (base, url) = (base(&st.uid), endpoint());
    let _ = BASE.set((base.clone(), url.clone()));
    let _ = thread::Builder::new().name("kuro-stats".into()).spawn(move || run(rx, &path, st, &base, &url));
}

fn run(rx: mpsc::Receiver<String>, path: &Path, mut st: Saved, base: &Value, url: &str) {
    let mut send = |ev: &str, props: Option<Value>| post(url, &body(base, ev, props), TIMEOUT);
    let save = |st: &Saved| {
        let _ = write_atomic(path, &serde_json::to_vec(st).unwrap_or_default());
    };
    on_start(&mut st, VERSION, &mut send);
    save(&st);
    let mut last_try = 0u64;
    loop {
        let today = day(now());
        // percobaan ping paling banyak sekali sejam: tanpa internet, fitur yang datang tidak memicu coba terus
        if st.day != today && now().saturating_sub(last_try) >= 3600 {
            last_try = now();
            if ping(&mut st, &today, &mut send) {
                save(&st);
            }
        }
        match rx.recv_timeout(HOUR) {
            Ok(ev) => {
                if event_ok(&ev) && feature_due(&mut st, &day(now()), &ev) {
                    save(&st);
                    send(&ev, None);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400), "2000-02-29");
        assert_eq!(day(1_704_067_199), "2023-12-31");
        assert_eq!(day(1_704_067_200), "2024-01-01");
        assert_eq!(day(1_796_083_200), "2026-12-01");
    }

    #[test]
    fn uid_is_a_v4_uuid_the_server_takes() {
        assert_eq!(uuid([0; 16]), "00000000-0000-4000-8000-000000000000");
        assert_eq!(uuid([0xff; 16]), "ffffffff-ffff-4fff-bfff-ffffffffffff");
        let fresh = fresh_uid();
        assert!(uid_ok(&fresh) && fresh.len() == 36 && fresh != fresh_uid(), "{fresh}");
        for bad in ["seven77", "has a gap", "under_score"] {
            assert!(!uid_ok(bad), "{bad}");
        }
        assert!(!uid_ok(&"k".repeat(65)));
    }

    #[test]
    fn app_name_is_the_one_registered_on_the_server() {
        assert_eq!(base("x")["app"], "tft-rank-tracker");
    }

    #[test]
    fn platform_labels() {
        assert_eq!(os_name(26_100), "Windows 11");
        assert_eq!(os_name(22_000), "Windows 11");
        assert_eq!(os_name(21_999), "Windows 10");
        assert_eq!(os_name(0), "Windows 10");
        assert_eq!(["x86_64", "aarch64", "x86"].map(arch_name), ["x64", "arm64", "ia32"]);
        assert_eq!(tag("de-DE_phoneb"), "de-DE");
        assert_eq!(tag("id-ID"), "id-ID");
        // PC ini menjawab build asli dan bahasa yang cukup pendek untuk server
        assert!(build() >= 10_240);
        let l = locale();
        assert!((2..=16).contains(&l.len()) && !l.contains('_'), "{l}");
    }

    fn boot(st: &mut Saved, delivered: bool) -> Vec<String> {
        let mut events = Vec::new();
        on_start(st, "1.2.0", &mut |ev, props| {
            events.push(format!("{ev}{}", props.map(|v| v.to_string()).unwrap_or_default()));
            delivered
        });
        events
    }

    #[test]
    fn install_once_then_update_until_it_arrives() {
        let mut st = Saved::default();
        assert_eq!(boot(&mut st, false), ["install"]);
        assert_eq!((st.installed, st.ver.as_str()), (0, "1.2.0"));
        assert_eq!(boot(&mut st, true), ["install"]);
        assert_eq!(st.installed, 1);
        assert!(boot(&mut st, true).is_empty());

        st.ver = "1.1.0".into();
        let update = r#"update{"from":"1.1.0"}"#;
        assert_eq!(boot(&mut st, false), [update]);
        assert_eq!(st.ver, "1.1.0", "disimpan lama, supaya dikirim lagi saat dibuka berikutnya");
        assert_eq!(boot(&mut st, true), [update]);
        assert_eq!(st.ver, "1.2.0");
    }

    #[test]
    fn ping_once_a_day_and_only_remembered_when_it_arrives() {
        let mut st = Saved::default();
        let mut calls = 0;
        assert!(!ping(&mut st, "2026-12-13", &mut |_, _| {
            calls += 1;
            false
        }));
        assert_eq!((st.day.as_str(), calls), ("", 1), "gagal: hari tidak disimpan, dicoba lagi");
        assert!(ping(&mut st, "2026-12-13", &mut |ev, _| {
            assert_eq!(ev, "ping");
            true
        }));
        assert_eq!(st.day, "2026-12-13");
        assert!(!ping(&mut st, "2026-12-13", &mut |_, _| panic!("sudah terkirim hari ini")));
        assert!(ping(&mut st, "2026-12-14", &mut |_, _| true), "hari baru");
    }

    #[test]
    fn a_feature_is_sent_once_a_day_and_again_the_next_day() {
        let mut st = Saved::default();
        assert!(feature_due(&mut st, "2026-12-13", "f_design_neon"));
        assert!(!feature_due(&mut st, "2026-12-13", "f_design_neon"), "dua kali di hari yang sama = satu kiriman");
        assert!(feature_due(&mut st, "2026-12-13", "f_in_obs"));
        // buka-tutup app: yang sudah dikirim ikut tersimpan di file
        let raw = serde_json::to_vec(&st).unwrap();
        let mut again: Saved = serde_json::from_slice(&raw).unwrap();
        assert!(!feature_due(&mut again, "2026-12-13", "f_design_neon"));
        assert!(feature_due(&mut again, "2026-12-14", "f_design_neon"), "hari berganti, terkirim lagi");
        assert_eq!(again.sent, ["f_design_neon"]);
    }

    #[test]
    fn saved_state_survives_a_round_trip_and_an_empty_file() {
        let st = Saved { uid: "abcd-1234".into(), installed: 1, ver: "1.0.0".into(), day: "2026-11-30".into(), fday: "2026-12-01".into(), sent: vec!["f_in_obs".into()] };
        let raw = serde_json::to_vec(&st).unwrap();
        assert_eq!(serde_json::from_slice::<Saved>(&raw).unwrap(), st);
        assert_eq!(serde_json::from_slice::<Saved>(b"{}").unwrap(), Saved::default());
    }

    #[test]
    fn saved_file_is_replaced_whole_and_leaves_no_temp_file() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("tft-rank-tracker-stats-{n}"));
        fs::create_dir(&dir).unwrap();
        let path = dir.join(FILE);
        write_atomic(&path, b"{\"uid\":\"first-long-one\"}").unwrap();
        write_atomic(&path, b"{\"uid\":\"two\"}").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{\"uid\":\"two\"}");
        let names: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [FILE]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_server_rule_for_event_names() {
        for ok in ["f_design_neon", "f_shape_kartu", "f_sync_ok", "f_all_games", "install", "ping"] {
            assert!(event_ok(ok), "{ok}");
        }
        for bad in ["", "F_neon", "f neon", "f_neon+", "_x", "1x", "f/x", &"a".repeat(33)] {
            assert!(!event_ok(bad), "{bad}");
        }
    }

    #[test]
    fn every_feature_name_passes_the_server_rule() {
        let names = crate::feature_names();
        assert_eq!(names.len(), 14 + 4 + 6);
        for n in names { assert!(event_ok(n) && n.starts_with("f_"), "{n}") }
    }

    #[test]
    fn folders_are_removed() {
        for (input, want) in [
            ("at f (file:///C:/Users/Budi%20Santoso/AppData/Local/Programs/app/main.rs:202:3)", "at f (main.rs:202:3)"),
            (r"at g (C:\Users\Budi Santoso\app\x.rs:10:5)", "at g (x.rs:10:5)"),
            (r"open 'D:\Rahasia\Kerja\config.json'", "open 'config.json'"),
            (r"at \\nas\share\lib\y.rs:1:1", "at y.rs:1:1"),
            ("at /home/budi/app/main.rs:3:4", "at main.rs:3:4"),
            (r"open 'C:\Users\D'Angelo Putra\x.json'", "open 'x.json'"),
            ("at a (file:///C:/Users/Budi%20(Kerja)/app/src/main.rs:9:1)", "at a (main.rs:9:1)"),
            (r"at b (C:\Program Files (x86)\Aplikasi\x.rs:1:1)", "at b (x.rs:1:1)"),
            (r"gambar 3/10 gagal di C:\Users\Budi\x.webp", "gambar 3/10 gagal di x.webp"),
            ("frame 1/2 gagal", "frame 1/2 gagal"),
            ("read/write error", "read/write error"),
            ("https:tanpa jalur", "https:tanpa jalur"),
            ("index 10 di luar batas (panjang 10)", "index 10 di luar batas (panjang 10)"),
        ] {
            assert_eq!(strip_dirs(input), want, "{input}");
        }
    }

    #[test]
    fn a_huge_input_is_cut_and_stays_fast() {
        let start = std::time::Instant::now();
        let out = strip_dirs(&"a/".repeat(5_000_000));
        assert!(out.chars().count() <= 20_000);
        assert!(start.elapsed() < Duration::from_millis(500), "{:?}", start.elapsed());
    }

    #[test]
    fn user_name_becomes_a_placeholder_everywhere() {
        assert_eq!(scrub_with("Budi gagal, folder Budi rusak", "Budi"), "<user> gagal, folder <user> rusak");
        assert_eq!(scrub_with(r"C:\Users\Budi\x.rs:1 Budi", "Budi"), "x.rs:1 <user>");
        assert_eq!(scrub_with("tanpa nama user", ""), "tanpa nama user");
    }

    #[test]
    fn error_report_is_cut_to_the_server_limits() {
        let long = "x".repeat(1000);
        let p = error_props(&long, &format!("baris pertama dibuang\n{long}\nketiga\nkeempat\nkelima dibuang"));
        assert_eq!(p["msg"].as_str().unwrap().chars().count(), 300);
        let stack = p["stack"].as_str().unwrap();
        assert!(stack.chars().count() <= 600 && !stack.contains("pertama") && !stack.contains("kelima"));
        assert_eq!(error_props("  ", "")["msg"], "Error", "pesan kosong terkirim sebagai Error");
    }

    #[test]
    fn crash_report_has_no_folder_and_only_fixed_text() {
        let at = Some((r"D:\Player One\.cargo\registry\src\slint-1.19\lib.rs", 42));
        assert_eq!(crash(at, None), "panic at lib.rs:42");
        assert_eq!(crash(Some(("src/model.rs", 7)), Some("teks tetap")), "panic at model.rs:7: teks tetap");
        assert_eq!(crash(None, None), "panic");
        let long: &'static str = Box::leak("é".repeat(400).into_boxed_str());
        assert_eq!(crash(None, Some(long)).chars().count(), 300);
    }

    #[test]
    fn only_a_folder_with_the_uninstaller_is_a_user_install() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("tft-rank-tracker-install-{n}"));
        fs::create_dir(&dir).unwrap();
        assert!(!is_install_dir(&dir));
        fs::write(dir.join(".cargo-lock"), b"").unwrap();
        assert!(!is_install_dir(&dir), "folder build cargo");
        fs::write(dir.join("unins000.exe"), b"").unwrap();
        assert!(is_install_dir(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Server uji: terima `n` sambungan, balas 204 dan kembalikan isi tiap permintaan.
    fn serve(listener: std::net::TcpListener, n: usize) -> thread::JoinHandle<Vec<String>> {
        thread::spawn(move || {
            use std::io::{Read, Write};
            (0..n)
                .map(|_| {
                    let (mut s, _) = listener.accept().unwrap();
                    let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
                    loop {
                        let got = s.read(&mut chunk).unwrap();
                        buf.extend_from_slice(&chunk[..got]);
                        let text = String::from_utf8_lossy(&buf).to_string();
                        if let Some(h) = text.find("\r\n\r\n") {
                            let len = text[..h]
                                .lines()
                                .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                                .unwrap_or(0);
                            if buf.len() >= h + 4 + len {
                                break;
                            }
                        }
                        if got == 0 {
                            break;
                        }
                    }
                    s.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").unwrap();
                    String::from_utf8_lossy(&buf).split("\r\n\r\n").nth(1).unwrap_or_default().to_string()
                })
                .collect()
        })
    }

    #[test]
    fn a_crash_report_reaches_the_server_once_and_without_folders() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/e", listener.local_addr().unwrap().port());
        let server = serve(listener, 2);
        let base = json!({ "app": APP, "uid": "test-uid-1234", "ver": "0", "os": "w", "arch": "x", "lang": "id-ID" });
        BASE.set((base, url)).unwrap();
        error(r"panic at C:\Users\Budi\src\model.rs:7", "");
        error(r"panic at C:\Users\Budi\src\model.rs:7", ""); // pesan yang sama: tidak dikirim lagi
        // panic hook sungguhan: teks tetap ikut, folder file tidak
        guard();
        let _ = std::panic::catch_unwind(|| panic!("teks tetap"));
        let got: Vec<Value> = server.join().unwrap().iter().map(|b| serde_json::from_str(b).unwrap()).collect();
        for g in &got {
            assert_eq!((g["app"].as_str(), g["ev"].as_str()), (Some(APP), Some("error")));
            assert!(!g.to_string().contains("Budi") && !g.to_string().contains("Users") && !g.to_string().contains("src\\"), "{g}");
        }
        assert_eq!(got[0]["props"]["msg"], "panic at model.rs:7");
        let hooked = got[1]["props"]["msg"].as_str().unwrap();
        assert!(hooked.starts_with("panic at stats.rs:") && hooked.ends_with(": teks tetap"), "{hooked}");
    }

    #[test]
    fn debug_builds_stay_silent_unless_a_test_server_is_named() {
        // tes jalan di build debug; TFT_RANK_TRACKER_STATS_URL tidak di-set di sini
        if std::env::var_os("TFT_RANK_TRACKER_STATS_URL").is_none() {
            assert!(!enabled());
        }
        assert_eq!(ENDPOINT, "https://dash.kurohiko.id/e");
    }

    /// Jaringan asli, manual: `cargo test live_post -- --ignored`. Nama app ini bukan yang terdaftar, jadi jawabannya 400
    /// dan tidak ada yang tersimpan.
    #[test]
    #[ignore]
    fn live_post() {
        let mut b = body(&base("00000000-0000-4000-8000-000000000000"), "ping", None);
        b["app"] = "tft-rank-tracker-dev-check".into();
        match ureq::post(ENDPOINT).timeout(TIMEOUT).send_json(b) {
            Err(ureq::Error::Status(400, _)) => {}
            other => panic!("harus 400, dapat {other:?}"),
        }
    }
}
