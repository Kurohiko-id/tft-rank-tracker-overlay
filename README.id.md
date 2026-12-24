<p align="center"><img src="assets/publik/banner-id.png" alt="TFT Rank Tracker Overlay: rank kamu, langsung di stream" width="100%"></p>

# TFT Rank Tracker Overlay

[English](README.md) · **Bahasa Indonesia**

Overlay rank Teamfight Tactics untuk OBS dan TikTok LIVE Studio: rank, LP, menang/kalah, 10 placement terakhir, dan rata-rata.
Ada 14 design, masing-masing 4 bentuk. Tiap overlay punya link sendiri, jadi satu scene bisa memakai beberapa sekaligus.
App tersedia dalam bahasa Inggris dan Indonesia; ganti di Pengaturan (Settings).

<a href="https://slint.dev"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/publik/made-with-slint-dark.svg"><img src="assets/publik/made-with-slint-light.svg" alt="Dibuat dengan Slint" width="140"></picture></a>

![14 design overlay](assets/publik/promo-design-id.png)

## Pasang

1. Unduh `TFTRankTrackerOverlay-Setup-<versi>.exe` dari [Releases](https://github.com/Kurohiko-id/tft-rank-tracker-overlay/releases/latest). Tidak perlu admin.
2. Isi Riot ID (`Nama#TAG`) dan Riot API key kamu. Key gratis diambil di [developer.riotgames.com](https://developer.riotgames.com).
   Development key mati tiap 24 jam; ambil yang baru di halaman yang sama.
3. Pilih design, lalu tekan **Salin link** (OBS) atau **Salin TikTok** (TikTok LIVE Studio).
4. Di OBS: tambah Browser Source, tempel link, isi lebar dan tinggi sesuai yang tertulis.

Installer belum ditandatangani. Kalau Windows SmartScreen muncul, tekan **More info**, lalu **Run anyway**.

| Bentuk | Ukuran |
|---|---|
| Strip | 756 x 110 |
| Kartu | 600 x 250 |
| Ringkas | 380 x 160 |
| Tegak | 240 x 420 |

![Empat bentuk overlay](assets/publik/promo-bentuk-id.png)

Tombol x menyembunyikan jendela ke tray, overlay tetap jalan. Keluar lewat menu ikon tray.

**Link TikTok tidak kebuka?** TikTok LIVE Studio menolak `127.0.0.1`, jadi link-nya memakai `overlay.kurohiko.id`, nama yang mengarah
ke PC kamu sendiri. Kalau DNS kamu memblokirnya, tambah baris `127.0.0.1 overlay.kurohiko.id` di file hosts Windows.

![Tampilan aplikasi](assets/publik/promo-app-id.png)

## Dari mana datanya

- **Riot API**, tiap 2 menit: rank, LP, dan placement.
- **File hasil game TFT di PC ini** (`%LOCALAPPDATA%\TFT\Saved\Logs\TFTEoGStats.json`): placement muncul begitu game selesai. Bisa dimatikan
  di Pengaturan. Hanya dibaca, tidak pernah diubah.

## Privasi

Halo, aku Kurohiko, pembuat app ini. Supaya tahu apa yang perlu diperbaiki, aku butuh beberapa angka dasar: berapa yang memasang, fitur
mana yang dipakai, dan versi Windows apa. Semuanya **anonim**, dan hanya salinan yang dipasang lewat installer yang mengirim.

**Yang dikirim:**
- ID acak yang dibuat saat app pertama dibuka. Tidak terhubung ke akun, nama, atau PC kamu.
- Versi app, Windows 10 atau 11, arsitektur, dan bahasa sistem.
- Negara, diperkirakan dari koneksi. Alamat IP tidak disimpan.
- Tanda saat app dipasang, diperbarui, dan dibuka (paling banyak sekali sehari).
- Fitur yang dipakai, paling banyak sekali sehari per fitur: design dan bentuk overlay yang tampil di OBS atau TikTok LIVE Studio, sinkron
  Riot berhasil, API key ditolak, dan dua saklar di Pengaturan kalau dimatikan.
- Kalau app crash: nama file kode, nomor baris, dan pesan error tetap dari kode, tanpa folder.

**Tidak pernah dikirim:** Riot ID, API key, rank, LP, hasil game, link overlay, atau lokasi file.

Angkanya masuk ke server milikku sendiri (`dash.kurohiko.id`), tidak dijual dan tidak dibagikan. Kodenya ada di [`src/stats.rs`](src/stats.rs).
Tidak mau mengirim apa pun? Blokir `dash.kurohiko.id` di firewall atau file hosts. App tetap berjalan normal.

Riot ID dan API key disimpan di `%APPDATA%\TFT Rank Tracker\config.json` di PC kamu, dan hanya dikirim ke Riot API. App juga mengecek
versi baru di GitHub saat dibuka dan sekali sehari sesudahnya. Tidak ada yang terpasang tanpa kamu tekan.

## Build dari kode

Rust stable (MSVC) di Windows: `cargo test`, lalu `cargo build --release`. Installer: `powershell -File installer\build.ps1` (Inno Setup 6).

## Dukung

[kurohiko.id](https://kurohiko.id) · [Saweria](https://saweria.co/Kurohiko) · [SociaBuzz](https://sociabuzz.com/kurohiko/tribe) · [Ko-fi](https://ko-fi.com/kurohikoid) · [kurohikotopup.com](https://kurohikotopup.com)

---

Jendela dibuat dengan [Slint](https://slint.dev). Lisensi komponen lain ada di `THIRD-PARTY-NOTICES.txt`.

TFT Rank Tracker Overlay tidak didukung oleh Riot Games dan tidak mencerminkan pandangan atau pendapat Riot Games maupun siapa pun yang
terlibat dalam pembuatan atau pengelolaan properti Riot Games. Riot Games dan semua properti terkait adalah merek dagang atau merek
terdaftar milik Riot Games, Inc.
