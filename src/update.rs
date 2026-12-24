// Update dari GitHub Releases: cek sekali sehari, unduh installer, cocokkan SHA-256, pasang setelah user menekan tombol.
// Semua jawaban dari internet dianggap tidak tepercaya: nama file dan alamat harus persis seperti yang diharapkan.
use ring::digest::{Context, SHA256};
use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PAGE: &str = "https://github.com/Kurohiko-id/tft-rank-tracker-overlay/releases/latest";
const API: &str = "https://api.github.com/repos/Kurohiko-id/tft-rank-tracker-overlay/releases/latest";
const DOWNLOAD: &str = "https://github.com/Kurohiko-id/tft-rank-tracker-overlay/releases/download/";
const HOSTS: [&str; 3] = ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"];
const SETUP: &str = "TFTRankTrackerOverlay-Setup-";
const MAX_SIZE: u64 = 64 << 20;
const SHARE_READ: u32 = 1;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const REPARSE_POINT: u32 = 0x0400;

#[derive(Clone, Debug, PartialEq)]
pub struct Release { pub version: String, url: String, sha256: String, size: u64 }

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.split('.');
    let mut out = [0; 3];
    for n in &mut out {
        let p = parts.next().filter(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()))?;
        *n = p.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

// Rilis yang lebih baru dari `current` dan semua pemeriksaannya lolos
fn parse(r: &Value, current: &str) -> Option<Release> {
    let tag = r["tag_name"].as_str()?;
    let version = tag.strip_prefix('v')?;
    if numbers(version)? <= numbers(current)? { return None }
    let name = format!("{SETUP}{version}.exe");
    let url = format!("{DOWNLOAD}{tag}/{name}");
    let a = r["assets"].as_array()?.iter().find(|a| a["name"] == name.as_str() && a["browser_download_url"] == url.as_str())?;
    let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    let size = a["size"].as_u64().filter(|s| (1..=MAX_SIZE).contains(s))?;
    (sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Release { version: version.into(), url, sha256, size })
}

// Ok(None) = sudah versi terbaru, atau belum ada rilis
pub fn check() -> Result<Option<Release>, ()> {
    match ureq::get(API).set("Accept", "application/vnd.github+json").set("User-Agent", "tft-rank-tracker").timeout(Duration::from_secs(15)).call() {
        Ok(r) => {
            let mut body = Vec::new();
            r.into_reader().take(1 << 20).read_to_end(&mut body).map_err(|_| ())?;
            Ok(parse(&serde_json::from_slice(&body).map_err(|_| ())?, VERSION))
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(_) => Err(()),
    }
}

fn host_ok(url: &str) -> bool {
    url.strip_prefix("https://").and_then(|r| r.split_once('/')).is_some_and(|(h, _)| HOSTS.contains(&h))
}
fn hex(c: Context) -> String { c.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect() }

fn download(r: &Release, path: &Path, progress: &dyn Fn(u32)) -> Option<()> {
    let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(30)).build();
    let mut url = r.url.clone();
    for _ in 0..5 {
        if !host_ok(&url) { return None }
        let res = agent.get(&url).set("User-Agent", "tft-rank-tracker").call().ok()?;
        if (300..400).contains(&res.status()) { url = res.header("Location")?.into(); continue }
        if res.status() != 200 { return None }
        // nama yang sudah ada di %TEMP% (sisa lama atau tautan) dihapus dulu, tidak pernah diikuti
        let _ = std::fs::remove_file(path);
        let mut file = OpenOptions::new().write(true).create_new(true).share_mode(SHARE_READ).open(path).ok()?;
        let (mut from, mut buf, mut got, mut last) = (res.into_reader().take(r.size + 1), vec![0; 64 * 1024], 0u64, 101);
        loop {
            let n = from.read(&mut buf).ok()?;
            if n == 0 { break }
            file.write_all(&buf[..n]).ok()?;
            got += n as u64;
            let pct = (got * 100 / r.size).min(100) as u32;
            if pct != last { last = pct; progress(pct) }
        }
        return (got == r.size && file.sync_all().is_ok()).then_some(());
    }
    None
}

// Buka lagi file yang sudah jadi sambil melarang program lain mengubahnya, lalu hitung SHA-256 lewat pegangan itu
fn locked(path: &Path, sha256: &str) -> Option<File> {
    let mut f = OpenOptions::new().read(true).share_mode(SHARE_READ).custom_flags(OPEN_REPARSE_POINT).open(path).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.file_attributes() & REPARSE_POINT != 0 { return None }
    let (mut c, mut buf) = (Context::new(&SHA256), vec![0; 64 * 1024]);
    loop {
        match f.read(&mut buf).ok()? { 0 => break, n => c.update(&buf[..n]) }
    }
    (hex(c) == sha256).then_some(f)
}

// Unduh, periksa, jalankan installer tanpa jendela. Installer menutup app ini lalu membukanya lagi.
pub fn install(r: &Release, progress: &dyn Fn(u32)) -> bool {
    let path: PathBuf = std::env::temp_dir().join(format!("{SETUP}{}.exe", r.version));
    let run = || {
        download(r, &path, progress)?;
        let file = locked(&path, &r.sha256)?;
        let started = std::process::Command::new(&path).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/UPDATE"]).spawn().ok();
        drop(file); // dipegang sampai proses jalan: yang jalan pasti yang sudah diperiksa
        started.map(drop)
    };
    let ok = run().is_some();
    if !ok { let _ = std::fs::remove_file(&path); }
    ok
}

// Installer dari update sebelumnya
pub fn cleanup() {
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let n = e.file_name();
        let ours = n.to_str().and_then(|n| n.strip_prefix(SETUP)?.strip_suffix(".exe")).is_some_and(|v| numbers(v).is_some());
        if ours { let _ = std::fs::remove_file(e.path()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn rilis(tag: &str, name: &str, url: &str, digest: &str, size: u64) -> Value {
        json!({ "tag_name": tag, "assets": [{ "name": name, "browser_download_url": url, "digest": digest, "size": size }] })
    }
    #[test]
    fn hanya_rilis_yang_sah() {
        let (n, u, d) = ("TFTRankTrackerOverlay-Setup-1.2.0.exe", format!("{DOWNLOAD}v1.2.0/TFTRankTrackerOverlay-Setup-1.2.0.exe"), format!("sha256:{}", "a".repeat(64)));
        assert_eq!(parse(&rilis("v1.2.0", n, &u, &d, 9), "1.1.9").unwrap().version, "1.2.0");
        assert!(parse(&rilis("v1.2.0", n, &u, &d, 9), "1.10.0").is_none(), "1.10 lebih baru dari 1.2");
        assert!(parse(&rilis("v1.2.0", n, &u, &d, 9), "1.2.0").is_none());
        for (t, n2, u2, d2, s) in [
            ("1.2.0", n, u.as_str(), d.as_str(), 9), ("v1.2.0-beta", n, &u, &d, 9), ("v1.2.0/../x", n, &u, &d, 9), ("v1.2.0", "lain.exe", &u, &d, 9),
            ("v1.2.0", n, "https://jahat.example/TFTRankTrackerOverlay-Setup-1.2.0.exe", &d, 9), ("v1.2.0", n, &u, "sha256:abc", 9), ("v1.2.0", n, &u, "", 9),
            ("v1.2.0", n, &u, &d, 0), ("v1.2.0", n, &u, &d, MAX_SIZE + 1),
        ] { assert!(parse(&rilis(t, n2, u2, d2, s), "1.0.0").is_none(), "{t} {n2} {u2} {d2} {s}") }
        assert!(host_ok("https://github.com/a") && host_ok("https://release-assets.githubusercontent.com/a?b"));
        for u in ["http://github.com/a", "https://github.com.jahat.example/a", "https://x@github.com/a", "https://github.com:1/a", "https://github.com"] { assert!(!host_ok(u), "{u}") }
    }
    #[test]
    fn file_diperiksa_lalu_dikunci() {
        let p = std::env::temp_dir().join(format!("tft-uji-{}.bin", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        assert!(locked(&p, &"0".repeat(64)).is_none());
        let f = locked(&p, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad").expect("sha256 abc");
        assert!(std::fs::write(&p, b"ganti").is_err() && std::fs::remove_file(&p).is_err(), "selama dipegang tidak bisa diubah");
        drop(f);
        std::fs::remove_file(&p).unwrap();
    }
}
