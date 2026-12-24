// Server overlay di 127.0.0.1: halaman, ikon rank, font (semua tertanam di exe), dan /stats.
use crate::Shared;
use std::thread;
use tiny_http::{Header, Response, Server};

pub const PORT: u16 = 47291; // tetap: link yang sudah ditempel di OBS memuat nomor ini
pub const MARK: &str = "tft-rank-tracker";
// TikTok LIVE Studio menolak 127.0.0.1 tapi menerima nama domain. DNS nama ini mengarah ke 127.0.0.1,
// jadi yang terbuka tetap server di PC sendiri.
pub const TIKTOK_HOST: &str = "overlay.kurohiko.id";

const PAGE: &str = include_str!("../web/overlay.html");
macro_rules! emblem { ($n:literal) => { ($n, include_bytes!(concat!("../assets/rank/", $n, ".png")).as_slice()) } }
pub const EMBLEMS: [(&str, &[u8]); 11] = [
    emblem!("unranked"), emblem!("iron"), emblem!("bronze"), emblem!("silver"), emblem!("gold"), emblem!("platinum"),
    emblem!("emerald"), emblem!("diamond"), emblem!("master"), emblem!("grandmaster"), emblem!("challenger"),
];

fn header(name: &str, value: &str) -> Header { Header::from_bytes(name.as_bytes(), value.as_bytes()).unwrap() }

fn file(path: &str) -> Option<(&'static [u8], &'static str)> {
    Some(match path {
        "/overlay" => (PAGE.as_bytes(), "text/html; charset=utf-8"),
        "/font.woff2" => (include_bytes!("../fonts/cinzel-latin.woff2"), "font/woff2"),
        "/lusitana.woff2" => (include_bytes!("../fonts/lusitana-bold-latin.woff2"), "font/woff2"),
        "/cabin.woff2" => (include_bytes!("../fonts/cabin-latin.woff2"), "font/woff2"),
        p => {
            let n = p.strip_prefix("/rank/")?.strip_suffix(".png")?;
            (EMBLEMS.iter().find(|e| e.0 == n)?.1, "image/png")
        }
    })
}

// Hanya nama yang memang kita pakai: situs lain yang domainnya diarahkan ke 127.0.0.1 tidak bisa membaca /stats.
fn host_ok(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(n, _)| n);
    ["127.0.0.1", "localhost", TIKTOK_HOST].iter().any(|h| name.eq_ignore_ascii_case(h))
}

// Design dan bentuk yang sedang tampil, untuk statistik. Yang dihitung hanya OBS dan link TikTok, bukan link biasa yang dibuka di browser.
// Nama event diambil dari daftar tetap; isi alamat tidak pernah ikut.
fn events(url: &str, agent: &str, host: &str) -> Vec<&'static str> {
    let tiktok = host.rsplit_once(':').map_or(host, |(n, _)| n).eq_ignore_ascii_case(TIKTOK_HOST);
    let app = if tiktok { "f_in_tiktok" } else if agent.contains("OBS/") { "f_in_obs" } else { return vec![] };
    let value = |key: &str| url.split_once('?').map_or("", |(_, q)| q).split('&').find_map(|p| p.strip_prefix(key)?.strip_prefix('='));
    let design = value("theme").and_then(|v| crate::DESIGNS.iter().find(|d| d.0 == v)).map(|d| d.3);
    let shape = value("shape").and_then(|v| crate::SHAPES.iter().find(|s| s.0 == v)).map(|s| s.1);
    match (design, shape) { (Some(d), Some(s)) => vec![app, d, s], _ => vec![] }
}

// Err = port dipakai. `show` dipanggil kalau instance kedua minta jendela ini tampil.
pub fn start(state: Shared, show: impl Fn() + Send + 'static) -> Result<(), String> {
    let server = Server::http(("127.0.0.1", PORT)).map_err(|e| e.to_string())?;
    thread::spawn(move || {
        for req in server.incoming_requests() {
            let get = |n: &'static str| req.headers().iter().find(|h| h.field.equiv(n)).map(|h| h.value.as_str().to_string());
            let url = req.url().split('?').next().unwrap_or("").to_string();
            let answer: Option<(Vec<u8>, &str)> = if !get("Host").is_some_and(|h| host_ok(&h)) { None } else {
                match url.as_str() {
                    "/stats" => {
                        for e in events(req.url(), &get("User-Agent").unwrap_or_default(), &get("Host").unwrap_or_default()) { crate::stats::track(e) }
                        let s = crate::lock(&state);
                        Some((s.stats.json(&s.cfg.theme).to_string().into(), "application/json"))
                    }
                    // header khusus: halaman web biasa tidak bisa mengirimnya, jadi tidak bisa memunculkan jendela
                    "/show" if get("X-Tracker").is_some() => { show(); Some((MARK.into(), "text/plain")) }
                    u => file(u).map(|(b, t)| (b.to_vec(), t)),
                }
            };
            let _ = match answer {
                Some((body, ctype)) => req.respond(Response::from_data(body).with_header(header("Content-Type", ctype)).with_header(header("Cache-Control", "no-store"))),
                None => req.respond(Response::empty(404)),
            };
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_dan_berkas() {
        assert!(host_ok("127.0.0.1:47291") && host_ok("overlay.kurohiko.id:47291") && host_ok("LOCALHOST"));
        assert!(!host_ok("jahat.example:47291") && !host_ok("overlay.kurohiko.id.jahat.example") && !host_ok(""));
        // semua berkas yang diminta overlay.html harus ada
        for p in PAGE.split("url(\"/").skip(1).filter_map(|s| s.split('"').next()) { assert!(file(&format!("/{p}")).is_some(), "{p}") }
        let obs = "Mozilla/5.0 Chrome/127.0 Safari/537.36 OBS/32.2.2";
        assert_eq!(events("/stats?theme=neon&shape=tegak", obs, "127.0.0.1:47291"), ["f_in_obs", "f_design_neon", "f_shape_tegak"]);
        assert_eq!(events("/stats?theme=neon&shape=tegak", "Chrome", "overlay.kurohiko.id:47291")[0], "f_in_tiktok");
        for (u, a) in [("/stats?theme=neon&shape=tegak", "Mozilla/5.0 Chrome/127.0"), ("/stats", obs), ("/stats?theme=%3Cscript%3E&shape=tegak", obs), ("/stats?theme=neon&shape=Budi%23ID1", obs)] {
            assert!(events(u, a, "127.0.0.1").is_empty(), "{u}");
        }
        for s in crate::SHAPES { assert!(PAGE.contains(&format!("{}: [", s.0))) }
        assert!(file("/rank/unranked.png").is_some() && file("/rank/../config.json").is_none());
    }
}
