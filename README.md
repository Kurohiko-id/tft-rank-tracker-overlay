<p align="center"><img src="assets/publik/banner.png" alt="TFT Rank Tracker Overlay: your rank, live on stream" width="100%"></p>

# TFT Rank Tracker Overlay

**English** · [Bahasa Indonesia](README.id.md)

A Teamfight Tactics rank overlay for OBS and TikTok LIVE Studio: rank, LP, wins and losses, your last 10 placements and the average.
14 designs, 4 shapes each. Every overlay has its own link, so one scene can use several at once. The app is in English and Indonesian.

<a href="https://slint.dev"><picture><source media="(prefers-color-scheme: dark)" srcset="assets/publik/made-with-slint-dark.svg"><img src="assets/publik/made-with-slint-light.svg" alt="Made with Slint" width="140"></picture></a>

![14 overlay designs](assets/publik/promo-design-en.png)

## Install

1. Download `TFTRankTrackerOverlay-Setup-<version>.exe` from [Releases](https://github.com/Kurohiko-id/tft-rank-tracker-overlay/releases/latest). No admin rights needed.
2. Enter your Riot ID (`Name#TAG`) and your Riot API key. Keys are free at [developer.riotgames.com](https://developer.riotgames.com).
   A development key stops working after 24 hours; get a new one on the same page.
3. Pick a design, then press **Copy link** (OBS) or **Copy TikTok** (TikTok LIVE Studio).
4. In OBS: add a Browser Source, paste the link and set the width and height shown next to it.

The installer is not code-signed yet. If Windows SmartScreen shows up, press **More info**, then **Run anyway**.

| Shape | Size |
|---|---|
| Strip | 756 x 110 |
| Card | 600 x 250 |
| Compact | 380 x 160 |
| Tall | 240 x 420 |

![Four overlay shapes](assets/publik/promo-bentuk-en.png)

The x button hides the window to the tray and the overlay keeps running. Quit from the tray icon menu.

**TikTok link does not open?** TikTok LIVE Studio rejects `127.0.0.1`, so that link uses `overlay.kurohiko.id`, a name that points to your
own PC. If your DNS blocks it, add the line `127.0.0.1 overlay.kurohiko.id` to the Windows hosts file.

![The app window](assets/publik/promo-app-en.png)

## Where the data comes from

- **Riot API**, every 2 minutes: rank, LP and placements.
- **The TFT end-of-game file on this PC** (`%LOCALAPPDATA%\TFT\Saved\Logs\TFTEoGStats.json`): the placement shows up as soon as a game ends.
  You can turn this off in the settings. The file is only read, never changed.

## Privacy

Hi, I'm Kurohiko, the developer of this app. To know what is worth improving, I need a few basic numbers: how many people install it, which
features are used and which Windows version you are on. All of it is **anonymous**, and only a copy installed with the installer sends anything.

**What is sent:**
- A random ID made the first time the app opens. It is not linked to your accounts, your name or your PC.
- App version, Windows 10 or 11, architecture and system language.
- Country, estimated from the connection. IP addresses are not stored.
- A note when the app is installed, updated and opened (at most once a day).
- Features in use, each counted at most once a day: the overlay design and shape shown in OBS or TikTok LIVE Studio, a successful Riot sync,
  a rejected API key, and the two switches in the settings when they are off.
- If the app crashes: the source file name, line and the fixed error text from the code, without folders.

**Never sent:** your Riot ID, API key, rank, LP, game results, overlay links or file paths.

The numbers go to my own server (`dash.kurohiko.id`). They are not sold or shared. The code is in [`src/stats.rs`](src/stats.rs).
To send nothing, block `dash.kurohiko.id` in your firewall or hosts file. The app keeps working the same.

Your Riot ID and API key stay in `%APPDATA%\TFT Rank Tracker\config.json` on your PC and are only sent to the Riot API. The app also checks
GitHub for a new version when it opens and once a day after that. Nothing is installed unless you press the button.

## Build from source

Rust stable (MSVC) on Windows: `cargo test`, then `cargo build --release`. Installer: `powershell -File installer\build.ps1` (Inno Setup 6).

## Support

[kurohiko.id](https://kurohiko.id) · [Saweria](https://saweria.co/Kurohiko) · [SociaBuzz](https://sociabuzz.com/kurohiko/tribe) · [Ko-fi](https://ko-fi.com/kurohikoid) · [kurohikotopup.com](https://kurohikotopup.com)

---

The window is made with [Slint](https://slint.dev). Licences of other components are in `THIRD-PARTY-NOTICES.txt`.

TFT Rank Tracker Overlay is not endorsed by Riot Games and does not reflect the views or opinions of Riot Games or anyone officially involved
in producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of Riot
Games, Inc.
