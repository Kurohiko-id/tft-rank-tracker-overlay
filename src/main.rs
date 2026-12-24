// TFT Rank Tracker Overlay: overlay rank TFT untuk OBS dan TikTok LIVE Studio + jendela di tray.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod dpi;
mod riot;
mod server;
mod stats;
mod tracker;
mod update;

use slint::{ComponentHandle, Image, Model, ModelRc, SharedPixelBuffer, VecModel};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tracker::{Config, Stats, Tracker};

slint::include_modules!();

// Bahasa teks: Inggris, atau Indonesia. Diganti dari Pengaturan.
static INDONESIAN: AtomicBool = AtomicBool::new(false);
pub fn tr<T>(en: T, id: T) -> T { if INDONESIAN.load(Ordering::Relaxed) { id } else { en } }

// Gambar contoh (rank Challenger) tiap design, urutan bentuk sama dengan `shapes` di app.slint.
type Pics = [&'static [u8]; 4];
macro_rules! design { ($id:literal, $name:literal) => { design!($id, $name, $name) }; ($id:literal, $en:literal, $id_name:literal) => { ($id, ($en, $id_name), [
    include_bytes!(concat!("../assets/pratinjau/", $id, "-strip.webp")).as_slice(), include_bytes!(concat!("../assets/pratinjau/", $id, "-kartu.webp")).as_slice(),
    include_bytes!(concat!("../assets/pratinjau/", $id, "-ringkas.webp")).as_slice(), include_bytes!(concat!("../assets/pratinjau/", $id, "-tegak.webp")).as_slice(),
], concat!("f_design_", $id)) } }
pub const DESIGNS: [(&str, (&str, &str), Pics, &str); 14] = [
    design!("panel", "TFT Panel"), design!("transparan", "TFT Transparent", "TFT Transparan"), design!("besar", "Hextech Large", "Hextech Besar"), design!("breakout", "Hextech Breakout"),
    design!("mahkota", "Hextech Crown", "Hextech Mahkota"), design!("cermin", "Hextech Mirror", "Hextech Cermin"), design!("hexrow", "Hex Row"), design!("ubin", "Tiles", "Ubin"),
    design!("hud", "HUD"), design!("matrix", "Matrix"), design!("kapsul", "Capsule", "Kapsul"), design!("neon", "Neon"),
    design!("manga", "Manga"), design!("cutin", "Anime Cut-in"),
];

// (bentuk, nama event statistik)
pub const SHAPES: [(&str, &str); 4] = [("strip", "f_shape_strip"), ("kartu", "f_shape_kartu"), ("ringkas", "f_shape_ringkas"), ("tegak", "f_shape_tegak")];
#[cfg(test)]
pub fn feature_names() -> Vec<&'static str> {
    DESIGNS.iter().map(|d| d.3).chain(SHAPES.iter().map(|s| s.1))
        .chain(["f_in_obs", "f_in_tiktok", "f_sync_ok", "f_key_rejected", "f_local_file_off", "f_all_games"]).collect()
}

pub struct State {
    pub cfg: Config,
    pub stats: Stats,
    status: String,
    ok: bool,
}
pub type Shared = Arc<Mutex<State>>;

pub fn lock(s: &Shared) -> std::sync::MutexGuard<'_, State> { s.lock().unwrap_or_else(|e| e.into_inner()) }

// Perkecil di sini sekali, pas di piksel layar: renderer software tidak menghaluskan gambar yang diperkecil.
type Pixels = SharedPixelBuffer<slint::Rgba8Pixel>;
fn picture(bytes: &[u8], w: f32, h: f32, scale: f32) -> Image { Image::from_rgba8_premultiplied(pixels(bytes, w, h, scale)) }
fn pixels(bytes: &[u8], w: f32, h: f32, scale: f32) -> Pixels {
    let Ok(img) = image::load_from_memory(bytes) else { return Pixels::new(1, 1) };
    let mut img = img.into_rgba8();
    // alpha dikalikan dulu supaya tepi transparan tidak jadi gelap
    for p in img.pixels_mut() { let a = p[3] as u16; for c in 0..3 { p[c] = (p[c] as u16 * a / 255) as u8 } }
    let (w, h) = ((w * scale).round().max(1.0), (h * scale).round().max(1.0));
    let fit = (w / img.width() as f32).min(h / img.height() as f32);
    let (iw, ih) = ((img.width() as f32 * fit).round().clamp(1.0, w) as u32, (img.height() as f32 * fit).round().clamp(1.0, h) as u32);
    let small = image::imageops::resize(&img, iw, ih, image::imageops::FilterType::CatmullRom);
    // kanvas penuh w x h dengan gambar di tengah: satu piksel gambar = satu piksel layar
    let mut canvas = image::RgbaImage::new(w as u32, h as u32);
    image::imageops::replace(&mut canvas, &small, ((w as u32 - iw) / 2) as i64, ((h as u32 - ih) / 2) as i64);
    // CatmullRom bisa membuat warna sedikit melebihi alpha; format premultiplied tidak mengizinkannya
    for p in canvas.pixels_mut() { for c in 0..3 { p[c] = p[c].min(p[3]) } }
    SharedPixelBuffer::clone_from_slice(canvas.as_raw(), w as u32, h as u32)
}

// Memperkecil semua gambar butuh ~0,5 detik, jadi dikerjakan di thread lain: jendela tidak boleh macet saat digeser
// ke monitor beda skala. Gambar lama tetap tampil sampai yang baru siap.
fn preview_pixels(shapes: &[(f32, f32)], design: usize, k: f32) -> Vec<Pixels> {
    shapes.iter().zip(DESIGNS[design].2).map(|(b, p)| pixels(p, b.0 * 0.74, b.1 * 0.74, k)).collect()
}
fn thumb_pixels(k: f32) -> Vec<Pixels> { DESIGNS.iter().map(|d| pixels(d.2[2], 123.5, 52.0, k)).collect() }
fn set_previews(ui: &AppWindow, list: Vec<Pixels>) {
    ui.set_previews(ModelRc::new(VecModel::from(list.into_iter().map(Image::from_rgba8_premultiplied).collect::<Vec<_>>())));
}
fn set_thumbs(ui: &AppWindow, list: Vec<Pixels>) {
    let list: Vec<Design> = DESIGNS.iter().zip(list).map(|(d, p)| Design { id: d.0.into(), name: tr(d.1.0, d.1.1).into(), thumb: Image::from_rgba8_premultiplied(p) }).collect();
    ui.set_designs(ModelRc::new(VecModel::from(list)));
}
fn shape_sizes(ui: &AppWindow) -> Vec<(f32, f32)> { ui.get_shapes().iter().map(|b| (b.w as f32, b.h as f32)).collect() }

// Siapkan gambar di latar; hasil yang sudah basi (skala atau design keburu ganti) dibuang.
fn prepare(ui: &AppWindow, with_thumbs: bool) {
    let (weak, shapes, design, k) = (ui.as_weak(), shape_sizes(ui), ui.get_design(), ui.get_skala());
    thread::spawn(move || {
        let big = preview_pixels(&shapes, design as usize, k);
        let _ = weak.upgrade_in_event_loop(move |ui| if ui.get_skala() == k && ui.get_design() == design { set_previews(&ui, big) });
        if !with_thumbs { return }
        let small = thumb_pixels(k);
        let _ = weak.upgrade_in_event_loop(move |ui| if ui.get_skala() == k { set_thumbs(&ui, small) });
    });
}

// 1247 -> "1,247"
fn thousands(n: i64) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}
fn clock() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:02}.{:02}", t.wHour, t.wMinute)
}

// Isi jendela dari state (dipanggil di thread UI).
fn fill(ui: &AppWindow, state: &Shared) {
    let s = lock(state);
    let (r, known) = (&s.stats.rank, !s.stats.name.is_empty());
    let raw = r["tier"].as_str().unwrap_or("");
    let cap: String = raw.chars().take(1).chain(raw.chars().skip(1).flat_map(char::to_lowercase)).collect();
    let div = if ["MASTER", "GRANDMASTER", "CHALLENGER"].contains(&raw) { "" } else { r["division"].as_str().unwrap_or("") };
    let (tier, lp, record) = if !s.cfg.ready() {
        (tr("Welcome", "Selamat datang").into(), String::new(), tr("Add your Riot ID and API key in Settings", "Isi Riot ID dan API key di Pengaturan").into())
    } else if !known {
        (tr("Waiting for data", "Menunggu data").into(), String::new(), String::new())
    } else if raw.is_empty() {
        ("Unranked".into(), String::new(), tr("No ranked games yet", "Belum ada game ranked").into())
    } else {
        (format!("{cap} {div}").trim().to_string(), format!("{} LP", thousands(r["lp"].as_i64().unwrap_or(0))), format!("{}W {}L", r["wins"], r["losses"]))
    };
    ui.set_tier(tier.into());
    ui.set_lp(lp.into());
    ui.set_record(record.into());
    ui.set_who(if known { format!("{} #{}", s.stats.name, s.stats.tag) } else { s.cfg.riot_id.replace('#', " #") }.into());
    let name = if raw.is_empty() { "unranked".into() } else { raw.to_lowercase() };
    let pic = server::EMBLEMS.iter().find(|e| e.0 == name).unwrap_or(&server::EMBLEMS[0]).1;
    ui.set_emblem(picture(pic, 100.0, 82.0, ui.get_skala()));
    ui.set_places(ModelRc::new(VecModel::from((0..10).map(|i| s.stats.places.get(i).copied().unwrap_or(0) as i32).collect::<Vec<_>>())));
    ui.set_avg(s.stats.avg().map_or("–".into(), |a| format!("{a:.2}")).into());
    ui.set_status(s.status.clone().into());
    ui.set_ok(s.ok);
}
fn redraw(ui: &slint::Weak<AppWindow>, state: &Shared) {
    let state = state.clone();
    let _ = ui.upgrade_in_event_loop(move |ui| fill(&ui, &state));
}

// Satu thread untuk semua data: file hasil game dicek tiap 2 detik, Riot API tiap 2 menit (30 detik selagi
// menunggu game yang baru selesai), atau segera saat diminta (Refresh / Simpan).
fn sync_loop(state: Shared, ui: slint::Weak<AppWindow>, wake: Receiver<()>) {
    // data contoh untuk foto dokumentasi; tidak ada di build rilis
    if cfg!(debug_assertions) && std::env::var_os("TFT_RANK_TRACKER_DEMO").is_some() {
        {
            let mut s = lock(&state);
            s.stats = Stats { name: "kurohiko.id".into(), tag: "yutub".into(), places: vec![1, 2, 3, 4, 5, 6, 7, 8, 1, 2],
                rank: serde_json::json!({ "tier": "CHALLENGER", "division": "I", "lp": 1000, "wins": 200, "losses": 100 }) };
            s.ok = true;
            s.status = tr("Synced 20.00", "Tersinkron 20.00").into();
        }
        redraw(&ui, &state);
        while wake.recv().is_ok() {}
        return;
    }
    let mut tracker = Tracker::default();
    let mut account = String::new();
    let (mut asked, mut next) = (true, Instant::now());
    loop {
        let mut cfg = lock(&state).cfg.clone();
        let id = format!("{}|{}", cfg.riot_id.to_lowercase(), cfg.api_key);
        if id != account { tracker = Tracker::default(); account = id }
        if !cfg.ready() {
            { let mut s = lock(&state); s.status = tr("No account yet", "Belum ada akun").into(); s.ok = false; s.stats = Stats::default(); }
            redraw(&ui, &state);
            if wake.recv().is_err() { return }
            continue;
        }
        // Tulis hasil hanya kalau akun tidak diganti selagi kita bekerja
        let asli = (cfg.riot_id.clone(), cfg.api_key.clone());
        let publish = |edit: &dyn Fn(&mut State)| {
            { let mut s = lock(&state); if s.cfg.riot_id == asli.0 && s.cfg.api_key == asli.1 { edit(&mut s) } }
            redraw(&ui, &state);
        };

        let synced = tracker.stats(&cfg).is_some();
        let new = synced && tracker.read_file(&cfg);
        if new { next = Instant::now() + Duration::from_secs(10) } // LP baru dihitung Riot setelah game selesai
        if new || asked {
            let stats = tracker.stats(&cfg);
            publish(&|s| {
                if let Some(st) = &stats { s.stats = st.clone() }
                if asked { s.status = tr("Getting data…", "Mengambil data…").into(); s.ok = true }
            });
        }
        if asked || Instant::now() >= next {
            let result = tracker.sync(&mut cfg);
            next = Instant::now() + Duration::from_secs(if tracker.pending() { 30 } else { 120 });
            match &result {
                Ok(()) => {
                    stats::track("f_sync_ok");
                    if !cfg.local_file { stats::track("f_local_file_off") }
                    if !cfg.ranked_only { stats::track("f_all_games") }
                }
                Err(e) if e.status == 401 || e.status == 403 => stats::track("f_key_rejected"),
                Err(_) => {}
            }
            let stats = tracker.stats(&cfg);
            publish(&|s| match &result {
                Ok(()) => {
                    let changed = s.cfg.riot_id != cfg.riot_id || s.cfg.puuid != cfg.puuid || s.cfg.cluster != cfg.cluster || s.cfg.platform != cfg.platform;
                    s.cfg.riot_id = cfg.riot_id.clone();
                    s.cfg.puuid = cfg.puuid.clone();
                    s.cfg.cluster = cfg.cluster.clone();
                    s.cfg.platform = cfg.platform.clone();
                    if changed { s.cfg.save() }
                    if let Some(st) = &stats { s.stats = st.clone() }
                    s.ok = true;
                    s.status = format!("{} {}", tr("Synced", "Tersinkron"), clock());
                }
                Err(e) => {
                    s.ok = false;
                    s.status = e.message.clone();
                    if stats.is_some() { s.status.push_str(tr(" Showing the last data.", " Menampilkan data terakhir.")) }
                }
            });
            // ejaan Riot ID dari Riot sendiri bisa beda dari yang diketik: itu bukan ganti akun
            if result.is_ok() { account = format!("{}|{}", cfg.riot_id.to_lowercase(), cfg.api_key) }
        }
        let wait = if cfg.local_file { Duration::from_secs(2) } else { next.saturating_duration_since(Instant::now()) };
        asked = match wake.recv_timeout(wait) {
            Ok(()) => { while wake.try_recv().is_ok() {} true }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
}

type Found = Arc<Mutex<Option<update::Release>>>;

// Cek update di latar. `manual` = user menekan tombol, jadi hasilnya selalu ditulis.
fn check_update(ui: slint::Weak<AppWindow>, found: Found, manual: bool) {
    let result = update::check();
    let text = match &result {
        Ok(Some(r)) => tr(format!("Version {} is available", r.version), format!("Versi {} tersedia", r.version)),
        Ok(None) => tr("You have the latest version", "Sudah versi terbaru").into(),
        Err(()) if manual => tr("Check failed. Try again later", "Gagal mengecek. Coba lagi nanti").into(),
        Err(()) => return,
    };
    let version = result.as_ref().ok().and_then(|r| r.as_ref()).map(|r| r.version.clone()).unwrap_or_default();
    if let Ok(r) = result { *found.lock().unwrap_or_else(|e| e.into_inner()) = r }
    let _ = ui.upgrade_in_event_loop(move |ui| { ui.set_new_version(version.into()); ui.set_update_text(text.into()); ui.set_update_busy(false) });
}

fn port_taken() -> String {
    let p = server::PORT;
    tr(format!("Port {p} is used by another program. Close it, then open this app again."), format!("Port {p} dipakai program lain. Tutup dulu, lalu buka app ini lagi."))
}

fn show(ui: &AppWindow) {
    ui.window().set_minimized(false);
    let _ = ui.show();
    dpi::to_front(ui);
}

// Jendela 1180 x 726 harus muat di layar kecil dengan skala besar (mis. laptop 1080p di 150%): kecilkan seperlunya.
// Hasil: skala, dan posisi supaya jendela muncul di tengah layar utama.
fn fit_screen() -> (f32, slint::PhysicalPosition) {
    use windows_sys::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};
    let mut area = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let dpi = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        GetDpiForSystem()
    } as f32 / 96.0;
    let mut scale = dpi;
    // 16 x 40: bingkai dan judul jendela Windows
    let fit = ((area.right - area.left) as f32 / 1196.0).min((area.bottom - area.top) as f32 / 766.0);
    if fit > 0.2 && fit < dpi && std::env::var_os("SLINT_SCALE_FACTOR").is_none() {
        // aman: belum ada thread lain
        unsafe { std::env::set_var("SLINT_SCALE_FACTOR", format!("{:.2}", (fit * 100.0).floor() / 100.0)) }
        scale = (fit * 100.0).floor() / 100.0;
    }
    let center = |from: i32, to: i32, content: f32, frame: f32| from + ((to - from) as f32 - content * scale - frame * dpi).max(0.0) as i32 / 2;
    (scale, slint::PhysicalPosition::new(center(area.left, area.right, 1180.0, 14.0), center(area.top, area.bottom, 726.0, 37.0)))
}

fn main() -> Result<(), slint::PlatformError> {
    // panic = "abort": catat pesan dan lokasi sebelum proses mati
    std::panic::set_hook(Box::new(|info| {
        let _ = std::fs::create_dir_all(tracker::app_dir());
        let _ = std::fs::write(tracker::app_dir().join("crash.log"), info.to_string());
    }));
    stats::guard();
    let _ = std::fs::create_dir_all(tracker::app_dir());
    let (k, position) = fit_screen();
    // renderer software: tidak butuh GPU, jadi tidak mengambil jatah game
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;

    let cfg = Config::load();
    INDONESIAN.store(cfg.lang == "id", Ordering::Relaxed);
    let first = !cfg.ready();
    let start = DESIGNS.iter().position(|d| d.0 == cfg.theme).unwrap_or(0) as i32;
    let state: Shared = Arc::new(Mutex::new(State { cfg, stats: Stats::default(), status: String::new(), ok: false }));
    let ui = AppWindow::new()?;

    let weak = ui.as_weak();
    let bound = server::start(state.clone(), move || { let _ = weak.upgrade_in_event_loop(|ui| show(&ui)); });
    if bound.is_err() {
        // izinkan instance yang sudah jalan maju ke depan: hak itu milik proses yang baru dibuka user, yaitu kita
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX) };
        // instance lain sudah jalan? minta ia tampil. Kalau bukan kita, port dipakai program lain.
        let other = ureq::get(&format!("http://127.0.0.1:{}/show", server::PORT)).set("X-Tracker", "1").timeout(Duration::from_secs(2)).call()
            .ok().and_then(|r| r.into_string().ok());
        if other.as_deref() == Some(server::MARK) { return Ok(()) }
    }

    ui.global::<L>().set_id(tr(false, true));
    ui.set_port(server::PORT as i32);
    ui.set_tiktok_host(server::TIKTOK_HOST.into());
    ui.set_design(start);
    // gambar pertama disiapkan sebelum jendela tampil, di skala yang akan dipakai
    set_thumbs(&ui, thumb_pixels(k));
    set_previews(&ui, preview_pixels(&shape_sizes(&ui), start as usize, k));
    let siap = std::cell::Cell::new(k);
    let (weak, s) = (ui.as_weak(), state.clone());
    ui.on_rescale(move || if let Some(ui) = weak.upgrade() {
        if siap.replace(ui.get_skala()) != ui.get_skala() { prepare(&ui, true) }
        fill(&ui, &s);
    });
    let weak = ui.as_weak();
    ui.on_pick(move |_| if let Some(ui) = weak.upgrade() { prepare(&ui, false) });
    let weak = ui.as_weak();
    ui.on_view(move |shape| {
        let Some(ui) = weak.upgrade() else { return };
        let Some(b) = ui.get_shapes().row_data(shape as usize) else { return };
        ui.set_big(picture(DESIGNS[ui.get_design() as usize].2[shape as usize], b.w as f32, b.h as f32, ui.get_skala()));
    });

    let (tx, rx): (Sender<()>, Receiver<()>) = channel();
    if bound.is_ok() {
        let (s, w) = (state.clone(), ui.as_weak());
        thread::spawn(move || sync_loop(s, w, rx));
        stats::start(tracker::app_dir());
    } else {
        lock(&state).status = port_taken();
    }
    fill(&ui, &state);

    let (weak, s) = (ui.as_weak(), state.clone());
    let open_settings = move || {
        let Some(ui) = weak.upgrade() else { return };
        {
            let st = lock(&s);
            ui.set_riot_id(st.cfg.riot_id.clone().into());
            ui.set_has_key(!st.cfg.api_key.is_empty());
            ui.set_local_file(st.cfg.local_file);
            ui.set_ranked_only(st.cfg.ranked_only);
        }
        ui.set_file_found(tracker::eog_file().is_file());
        ui.set_form_error("".into());
        ui.set_settings_open(true);
    };
    if first && bound.is_ok() { open_settings() }
    ui.on_open_settings(open_settings);

    let (weak, s, t) = (ui.as_weak(), state.clone(), tx.clone());
    ui.on_save(move |id, key, local_file, ranked_only| {
        let Some(ui) = weak.upgrade() else { return };
        let (id, key) = (id.trim().to_string(), key.trim().to_string());
        if !id.split_once('#').is_some_and(|(n, t)| !n.trim().is_empty() && !t.trim().is_empty() && !t.contains('#')) {
            return ui.set_form_error(tr("Your Riot ID must look like Name#TAG.", "Riot ID harus berbentuk Nama#TAG.").into());
        }
        {
            let mut st = lock(&s);
            if key.is_empty() && st.cfg.api_key.is_empty() { return ui.set_form_error(tr("Enter your API key.", "API key belum diisi.").into()) }
            // key dikirim sebagai header: hanya huruf, angka, dan tanda hubung
            if !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return ui.set_form_error(tr("That API key has characters it should not. Copy it again from the Riot site.", "API key berisi karakter yang tidak dikenal. Salin ulang dari situs Riot.").into()) }
            let new_key = !key.is_empty() && key != st.cfg.api_key;
            if new_key || !id.eq_ignore_ascii_case(&st.cfg.riot_id) { st.cfg.reset_account(); st.stats = Stats::default(); }
            st.cfg.riot_id = id;
            if new_key { st.cfg.api_key = key }
            st.cfg.local_file = local_file;
            st.cfg.ranked_only = ranked_only;
            st.cfg.save();
        }
        ui.set_settings_open(false);
        fill(&ui, &s);
        let _ = t.send(());
    });
    let tray = Tray::new()?;
    tray.global::<L>().set_id(tr(false, true));
    let (weak, s, t, tr_tray, ok) = (ui.as_weak(), state.clone(), tx.clone(), tray.as_weak(), bound.is_ok());
    ui.on_set_lang(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        INDONESIAN.store(id, Ordering::Relaxed);
        { let mut st = lock(&s); st.cfg.lang = tr("en", "id").into(); st.cfg.save(); if !ok { st.status = port_taken() } }
        ui.global::<L>().set_id(id);
        if let Some(tray) = tr_tray.upgrade() { tray.global::<L>().set_id(id) }
        let names: Vec<Design> = ui.get_designs().iter().zip(DESIGNS).map(|(d, n)| Design { name: tr(n.1.0, n.1.1).into(), ..d }).collect();
        ui.set_designs(ModelRc::new(VecModel::from(names)));
        ui.set_update_text("".into());
        ui.set_form_error("".into());
        fill(&ui, &s);
        let _ = t.send(()); // teks status ditulis ulang oleh sinkron berikutnya
    });
    let weak = ui.as_weak();
    ui.on_copy(move |link, done| {
        let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(link.to_string())).is_ok();
        if let Some(ui) = weak.upgrade() { ui.invoke_say(if ok { done } else { tr("Copy failed. Select the link below and press Ctrl+C.", "Gagal menyalin. Blok link di bawah, lalu Ctrl+C.").into() }) }
    });
    ui.on_open_link(|url| { let _ = open::that_detached(url.as_str()); });
    ui.on_refresh(move || { let _ = tx.send(()); });

    ui.set_app_version(update::VERSION.into());
    let found = Found::default();
    let (weak, f) = (ui.as_weak(), found.clone());
    if bound.is_ok() {
        thread::spawn(move || {
            update::cleanup();
            thread::sleep(Duration::from_secs(10));
            loop {
                check_update(weak.clone(), f.clone(), false);
                thread::sleep(Duration::from_secs(24 * 3600));
            }
        });
    }
    // Satu tombol: cek dulu, dan kalau sudah ketemu versi baru, pasang
    let weak = ui.as_weak();
    ui.on_update(move || {
        let Some(ui) = weak.upgrade() else { return };
        let release = found.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if release.is_some() && !stats::installed() { let _ = open::that_detached(update::PAGE); return }
        ui.set_update_busy(true);
        let (weak, found) = (weak.clone(), found.clone());
        let Some(r) = release else {
            ui.set_update_text(tr("Checking…", "Mengecek…").into());
            thread::spawn(move || check_update(weak, found, true));
            return;
        };
        ui.set_update_text(tr("Downloading…", "Mengunduh…").into());
        thread::spawn(move || {
            let w = weak.clone();
            let ok = update::install(&r, &move |pct| { let _ = w.upgrade_in_event_loop(move |ui| ui.set_update_text(format!("{} {pct}%", tr("Downloading", "Mengunduh")).into())); });
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_update_busy(ok); // berhasil: installer sebentar lagi menutup app ini
                ui.set_update_text(if ok { tr("Installing…", "Memasang…") } else { tr("Update failed. Try again later", "Update gagal. Coba lagi nanti") }.into());
            });
        });
    });

    // Tombol x = sembunyi ke tray (overlay tetap hidup); keluar lewat menu tray.
    let weak = ui.as_weak();
    tray.on_show_window(move || { if let Some(ui) = weak.upgrade() { show(&ui) } });
    let (weak, t) = (ui.as_weak(), tray.as_weak());
    ui.on_version_found(move || if let (Some(ui), Some(tray)) = (weak.upgrade(), t.upgrade()) { tray.set_new_version(ui.get_new_version()) });
    let weak = ui.as_weak();
    tray.on_update(move || { if let Some(ui) = weak.upgrade() { show(&ui); ui.invoke_update() } });
    tray.on_quit(|| { let _ = slint::quit_event_loop(); });
    // port bentrok: tidak ada gunanya tinggal di tray, x = keluar
    if bound.is_err() { ui.window().on_close_requested(|| { let _ = slint::quit_event_loop(); slint::CloseRequestResponse::HideWindow }); }

    tray.show()?;
    dpi::keep_size(&ui);
    ui.window().set_position(position);
    ui.show()?;
    slint::run_event_loop_until_quit()
}
