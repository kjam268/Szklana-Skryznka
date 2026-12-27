<p align="center">
  <img src="Szklana Skryznka/.github/banner.jpg" alt="Szklana Skryznka — Personal Broadcast Automation Station" width="100%" />
</p>

<h1 align="center">SZKLANA SKRYZNKA</h1>

<p align="center">
  <strong>Turn your personal media library into a 24/7 programmable television station.</strong><br/>
  A local-first, offline-capable broadcast automation studio for <strong>macOS</strong> and <strong>Windows</strong> — built with Tauri 2, Rust, React 19, SQLite, and FFmpeg.
</p>

<p align="center">
  <a href="https://kjam268.github.io/Szklana-Skryznka/">
    <img src="https://img.shields.io/badge/Website-kjam268.github.io-06b6d4?style=for-the-badge&logo=githubpages&logoColor=white" alt="Website" />
  </a>
  <a href="https://github.com/kjam268/Szklana-Skryznka/releases/latest">
    <img src="https://img.shields.io/badge/Release-v0.9.6-f97316?style=for-the-badge&logo=github&logoColor=white" alt="Latest Release" />
  </a>
  <a href="https://github.com/kjam268/Szklana-Skryznka/releases/latest">
    <img src="https://img.shields.io/badge/Platforms-macOS_%7C_Windows-1e293b?style=for-the-badge&logo=apple&logoColor=white" alt="macOS & Windows" />
  </a>
  <a href="https://tauri.app">
    <img src="https://img.shields.io/badge/Tauri-2.0-FFC131?style=for-the-badge&logo=tauri&logoColor=black" alt="Tauri 2" />
  </a>
  <a href="https://www.rust-lang.org">
    <img src="https://img.shields.io/badge/Rust-2021-CE422B?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-22c55e?style=for-the-badge&logo=open-source-initiative&logoColor=white" alt="MIT License" />
  </a>
</p>

<p align="center">
  <a href="https://kjam268.github.io/Szklana-Skryznka/"><strong>🌐 Live Website</strong></a> ·
  <a href="docs/USER_GUIDE.md"><strong>📘 Exhaustive User Guide</strong></a> ·
  <a href="docs/TECHNICAL_GUIDE.md"><strong>⚙️ Exhaustive Technical Guide</strong></a> ·
  <a href="https://github.com/kjam268/Szklana-Skryznka/releases/latest"><strong>⬇️ Download</strong></a>
</p>

---

## Documentation Hub

| Document | Audience | What's Inside |
|---|---|---|
| **[User Guide](docs/USER_GUIDE.md)** | Operators & Viewers | Installation, initial setup, API keys, every page in detail (On Air, The Grid, Library, Database Viewer, Statistics, Smart Suggestions, Watchlist, Settings, TV Window, Browser Player), keyboard shortcuts, auto-updates, and troubleshooting. |
| **[Technical Guide](docs/TECHNICAL_GUIDE.md)** | Developers & Contributors | Full system architecture, Rust & React module maps, all 60+ Tauri IPC commands, SQLite schema & migrations, HLS transcoding & local HTTP server (port 8098), scanner/deduplication/VQS algorithms, Tauri v2 auto-updater & signing, and CI/CD release pipeline. |
| **[Landing Website](https://kjam268.github.io/Szklana-Skryznka/)** | Everyone | Interactive showcase, macOS & Windows download links, feature breakdown, and documentation portal. |

---

## What Is Szklana Skryznka?

**Szklana Skryznka** (*Polish for "Glass Box"*) is a self-hosted, local-first **TV station playout and broadcast automation desktop app**. Point it at your local movie, TV show, anime, or documentary folders and it:

1. **Indexes & Enriches First** — Automatically scans watched folders on startup and monitors them live via the OS filesystem watcher (`notify`), deduplicates movies safely (without collapsing TV/Anime series), and prioritizes fast concurrent online metadata enrichment (4 workers × batches of 40) to fetch posters, backdrops, cast, directors, genres, synopses, IMDb/RT ratings, and best-matched **EN + FR subtitles** (via OpenSubtitles `moviehash` + weighted scoring) from **TMDb** (v3 API Key or v4 Read Access Token), **OMDb**, **TVmaze**, **Jikan / AniList**, and **OpenSubtitles**.
2. **Scores & Modernizes Quietly in the Background** — Runs a low-resource 2-pass **Reference-Benchmarked Video Quality Score (0–100% VQS)** (Pass 1 instant `ffprobe` estimate → Pass 2 `-vn` EBU R128 loudness + 5 strategic keyframes), fetches missing EN/FR subtitles automatically during idle time, and optionally retires legacy video codecs (`MPEG-2`, `MPEG-4`, `Xvid`, `DivX`, `WMV`, `FLV`) to **10-bit AV1 (`libsvtav1`)** with tray-bar progress and safe backup/rollback verification.
3. **Schedules** — Build 7-day schedules manually via drag-and-drop in **The Grid**, apply reusable **Schedule Templates**, or auto-fill gaps using **Channel Profiles** (Classic Movie, Documentary, Anime, Educational, Mixed Family) with strict per-channel isolation, local-timezone watershed rules, and rotation policies.
4. **Broadcasts Live Across 3 Synchronized Outputs** — Feeds all three outputs from a single 10-bit-safe (`yuv420p`) FFmpeg HLS broadcast pipeline (`-readrate 1 -readrate_initial_burst 12 -readrate_catchup 1.5`) with atomic playlist writes, full MKV embedded + external formatted subtitle support (`<i>`, `<b>`, `<u>`, `<font>`), customizable subtitle styling, and multi-language audio switching:
   - **Control Room Monitor** (*On Air* view, muted by default, live-edge seeking, in-preview subtitles)
   - **Dedicated TV Window** (*TvClient*, borderless secondary display with unified cinematic hover overlay & 2-minute movie intro card)
   - **Network / LAN Browser Player** (`http://<host-ip>:8098/player`, 100% offline-capable with locally bundled `hls.min.js`, strict CSP, 5-second auto-hide overlay, click-outside dismiss, and EN/FR centered unmute prompt)
5. **Celebrates Global Culture** — Includes **20 cultural celebration themes** from around the world with full-bleed themed artwork, animated particles, **full-theme icons across the app, favicon, tray, Dock & Alt-Tab** (exclusively during active celebrations), extended cultural stories & movie/series/book references in **Settings → About**, and a **Hide Seasonal Themes** toggle.
6. **Speaks English & French, Customizable & Self-Updating** — Built-in **English / Français** interface switcher, **customizable keyboard shortcuts** (**Settings → Shortcuts**), **watched folder management** directly in **Settings → Library & DB**, and a signed **Auto-Updater** for **macOS** (Apple Silicon & Intel) and **Windows** (NSIS/MSI).

> **100% Local-First Privacy**: Your media files, SQLite database, playback history, and API keys stay strictly on your machine. External APIs are completely optional.

---

## Key Capabilities

| Area | Highlights |
|---|---|
| **3-Stream Synchronized Broadcast** | 10-bit-safe (`yuv420p`) FFmpeg HLS pipeline (`Low` / `Standard` / `High` / `Passthrough`) with hardware H.264 acceleration (`VideoToolbox` / `NVENC` / `QSV` / `MediaFoundation`), `-accurate_seek`, `-readrate 1 -readrate_initial_burst 12 -readrate_catchup 1.5`, `temp_file` atomic manifests, async Tokio HTTP/HLS server (`:8098`), locally bundled `hls.min.js` (100% offline), live multi-language audio switching (`POST` CSRF-protected), embedded MKV + external SRT/VTT subtitles with **Confidence-Gated Auto-Sync** (reference track + audio VAD + persisted SQLite offsets), rich tag rendering (`<i>`, `<b>`, `<u>`, `<font>`), global **Subtitle Appearance** settings, 2-minute movie intro card, and unified auto-hiding overlay across **On Air**, **TV Client**, and **Web/LAN Player**. |
| **Smart Per-Type Metadata & Custom DBs** | Multi-signal candidate scoring (title/original-title similarity + year + votes), direct **TMDb URL/ID** paste support, automatic per-type database routing (**TMDb**, **TheTVDB v4**, **OMDb** via exact `imdb_id`, **AniList**, **TVmaze**), plus a built-in **Custom REST/JSON Database Builder** with starter presets, tooltips, 60-second tutorial, and live query tester in **Settings → API Keys**. |
| **5-Stage Priority Background Engine** | **Stage 0:** Concurrent online metadata backfill → **Stage 1:** Pass 1 `ffprobe` / bundled `ffmpeg` exact duration & stream metadata → **Stage 2:** Pass 2 low-resource EBU R128 loudness + 5-keyframe sharpness scoring → **Stage 3 (Idle, Opt-In):** Legacy-codec → 10-bit AV1 (`libsvtav1`) conversion with duration verification & rollback safety → **Stage 4 (Idle):** Automated EN + FR best-subtitle fetcher using OpenSubtitles `moviehash` + weighted scoring with 12h quota backoff. |
| **Unified 0–100% Quality Scoring (VQS)** | Benchmarked against a 4K 10-bit HDR + lossless surround reference (Video 75% + Audio 25%), synced automatically between card badges and the Metadata Inspector. |
| **The Grid (7-Day EPG & Rollover)** | Rolling Monday–Sunday 07:00–07:00 broadcast timeline with **multi-day overnight rollover** (programs extending past 06:30/07:00 carry over onto the next day's morning slots with continuation badges), strict multi-channel isolation, 15-minute snap increments, smart overlap auto-resolution, conflict side-by-side layout, reusable **Schedule Templates**, and slide-out Library drawer. |
| **Media Library, Custom Filters & Renamer** | Automatic startup scan + live OS filesystem watcher (`notify`), **customizable Library tabs & filters** in Settings, auto-hiding red **`Troubled`** tab for 0-duration or broken files, **Automatic Media Renaming** with presets (`Plex / Jellyfin`, `Broadcast Archive`, `Clean Dots`) + dry-run preview + co-located `.srt` syncing, black `"NO POSTER"` fallback, TV show season/episode grouping, bulk actions, and **★ AUTO EN / ★ AUTO FR** subtitle downloads. |
| **20 Global Cultural Themes & Icons** | Automatic calendar-driven studio palettes with full-bleed background artwork, animated particles, and **full-theme icons** across sidebar, favicon, system tray, Dock & Alt-Tab (active only during the celebration). Random selection on overlapping dates, rich cultural essays + curated movies/series/books/sources in **Settings → About**, and **Hide Seasonal Themes** toggle in **Settings → Appearance**. |
| **Settings, i18n & Custom Shortcuts** | **English / Français** interface language switcher, interactive **Settings → Shortcuts** key rebinding (with reset to defaults), backend **TEST** buttons for all 4 APIs (TMDb v3/v4, OMDb, AniList, OpenSubtitles), credential tooltips, **Subtitle Appearance** live preview, atomic 4-target database purge, and Git-bound version display (`v0.9.6`). |
| **Discovery, Analytics & Bulk Editor** | Offline 100k reference movie catalog, Genre Affinity suggestions weighted by play counts, Acquisition Watchlist, **Genre Affinity Heatmap** (7-day × top 15 genres), Duplicate Checksum/Title audit, and AG Grid spreadsheet with live autosave + CSV import/export. |
| **Cross-Platform Auto-Updater** | Signed Tauri v2 updater (`tauri-plugin-updater`) checking GitHub Releases on launch & on demand in **Settings → About**, with progress bar and one-click install & relaunch. |

---

## Quick Start

### Option A: Download Prebuilt Binary (Recommended)

Download the latest signed installer from **[GitHub Releases](https://github.com/kjam268/Szklana-Skryznka/releases/latest)**:

- **macOS (Apple Silicon & Intel)**: `.dmg` / `.app.tar.gz`
- **Windows (x64)**: `.exe` (NSIS installer) / `.msi`

Once installed, the built-in **Auto-Updater** keeps the app current automatically.

### Option B: Build from Source

#### Prerequisites

| Tool | Minimum Version | Notes |
|---|---|---|
| **Node.js** | 20+ | Comes with `npm` |
| **Rust** | 1.85+ | Install via [rustup.rs](https://rustup.rs) |
| **FFmpeg & FFprobe** | 6.0+ | `brew install ffmpeg` (macOS) or `winget install Gyan.FFmpeg` (Windows) — `libsvtav1` recommended for idle legacy AV1 conversion |

#### Commands

```bash
# 1. Clone the repository
git clone https://github.com/kjam268/Szklana-Skryznka.git
cd "Szklana-Skryznka/Szklana Skryznka"

# 2. Install frontend dependencies
npm install

# 3. Bundle FFmpeg sidecar for your target triple
mkdir -p src-tauri/binaries
# macOS Apple Silicon:
cp "$(which ffmpeg)" src-tauri/binaries/ffmpeg-aarch64-apple-darwin
# macOS Intel:
# cp "$(which ffmpeg)" src-tauri/binaries/ffmpeg-x86_64-apple-darwin
# Windows x64 (PowerShell):
# Copy-Item (Get-Command ffmpeg).Source src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe

# 4. Run in development mode (with hot-reload)
npm run tauri dev

# 5. Build production installer + updater artifacts
npm run tauri build
```

---

## Architecture Overview

```
┌────────────────────────────────────────────────────────────────────────────┐
│                        FRONTEND (React 19 + Vite 7)                        │
│  OnAir · Grid · Library · Database · Health · Suggestions · Watchlist      │
│  Settings · TvClient · UpdateBanner · 21 Seasonal Themes · Zustand Stores  │
└──────────────────────────────────┬─────────────────────────────────────────┘
                                   │ Tauri v2 IPC (60+ typed commands)
┌──────────────────────────────────▼─────────────────────────────────────────┐
│                       BACKEND (Rust + Tokio + Tauri 2)                     │
│  lib.rs          — App bootstrap, tray, FS watcher, 4-stage idle worker    │
│  commands.rs     — IPC handlers, HLS server (:8098), real-time transcoder  │
│  scanner.rs      — Recursive scan, TMDb/OMDb/TVmaze/Jikan, deduplication   │
│  scheduler.rs    — 5 Channel Profiles, gap detection, rotation rules       │
│  playout.rs      — Real-time linear schedule state & millisecond offset    │
│  media_engine.rs — FFprobe JSON, EBU R128, blur/block metrics, 0–100% VQS  │
│  secrets.rs      — Local SQLite API credential storage helper              │
│  db.rs           — SQLite WAL pool (sqlx 0.8), auto-migrations, 100k seed  │
└───────────────┬──────────────────┬─────────────────────────┬───────────────┘
                │                  │                         │
         SQLite (WAL)       FFmpeg / FFprobe        HTTP Server (:8098)
     szklana_skryznka.db  (HLS + Probe + AV1)     /player · /hls · /api
```

---

## Keyboard Shortcuts (Customizable in Settings → Shortcuts)

All shortcuts below can be rebound to any key in **Settings → Shortcuts** (and reset to defaults at any time):

| Shortcut | Scope | Action |
|---|---|---|
| `?` | Global | Toggle Keyboard Shortcuts cheatsheet |
| `Esc` | Global / Library | Close modal / Clear search & all filters |
| `Space` | On Air | Toggle monitor mute |
| `S` | On Air | Cycle subtitle track |
| `A` | On Air | Cycle audio track |
| `←` / `→` | The Grid | Previous / Next week |
| `T` | The Grid | Jump to current week |
| `L` | The Grid | Toggle Library slide-out drawer |

---

## CI/CD, Releases & Auto-Updater

- **Continuous Integration ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)):** Runs on every push/PR to `main` on `ubuntu-latest` (Node 22 + stable Rust) — TypeScript typecheck, Vite production build, `npm audit`, `cargo test --lib` (24 unit & fresh-install migration tests), `cargo clippy --all-targets -- -D warnings`, and pinned `cargo audit` (with documented upstream waivers in [`.cargo/audit.toml`](Szklana%20Skryznka/src-tauri/.cargo/audit.toml)).
- **Automated Releases ([`.github/workflows/release.yml`](.github/workflows/release.yml)):** Pushing a tag matching `v*` (e.g. `git tag v0.9.6 && git push origin v0.9.6`) automatically syncs all manifests via `scripts/sync-version.mjs`, verifies SHA-256 checksums for all macOS & Windows FFmpeg static binaries, builds macOS (arm64 + x64 on `macos-latest`) and Windows (x64) bundles with signed Auto-Updater archives, generates `latest.json`, and publishes a GitHub Release.
- **Documentation Website ([`.github/workflows/pages.yml`](.github/workflows/pages.yml)):** Deploys [`docs/`](docs/) to GitHub Pages automatically.

See the **[Technical Guide — Auto-Updater & Release Engineering](docs/TECHNICAL_GUIDE.md#11-auto-updater--release-engineering)** for signing key generation and GitHub Secrets setup.

---

## License

---

## Metadata & Subtitle Databases

Szklana Skryznka integrates with the following community and open media databases (all optional — works 100% offline once your library & artwork are cached):

<p align="center">
  <a href="https://www.themoviedb.org/"><img src="https://www.themoviedb.org/assets/2/v4/logos/v2/blue_short-8e7b30f73a4020692ccca9c88bafe5dcb6f8a62a4c6bc55cd9ba82bb2cd95f6c.svg" alt="TMDb" height="28" /></a>
  &nbsp;&nbsp;&nbsp;
  <a href="https://thetvdb.com/"><img src="https://thetvdb.com/images/logo.svg" alt="TheTVDB" height="28" /></a>
  &nbsp;&nbsp;&nbsp;
  <a href="https://www.omdbapi.com/"><img src="https://img.shields.io/badge/OMDb-IMDb_%26_Rotten_Tomatoes-F5C518?style=for-the-badge&logo=imdb&logoColor=black" alt="OMDb" height="28" /></a>
  &nbsp;&nbsp;&nbsp;
  <a href="https://anilist.co/"><img src="https://img.shields.io/badge/AniList-Anime_Metadata-02A9FF?style=for-the-badge&logo=anilist&logoColor=white" alt="AniList" height="28" /></a>
  &nbsp;&nbsp;&nbsp;
  <a href="https://www.tvmaze.com/"><img src="https://img.shields.io/badge/TVmaze-TV_Series-3C948B?style=for-the-badge" alt="TVmaze" height="28" /></a>
  &nbsp;&nbsp;&nbsp;
  <a href="https://www.opensubtitles.com/"><img src="https://img.shields.io/badge/OpenSubtitles-Multi--Language_Subtitles-111827?style=for-the-badge" alt="OpenSubtitles" height="28" /></a>
</p>

| Database | Role in Szklana Skryznka | API Key |
| :--- | :--- | :--- |
| **[TMDb](https://www.themoviedb.org/)** | Primary movies, documentaries & TV metadata, posters, backdrops, cast & directors | Free v3/v4 key |
| **[TheTVDB](https://thetvdb.com/)** | TV series, docuseries, specials & archival film fallback (v4 API) | Free v4 key |
| **[OMDb](https://www.omdbapi.com/)** | IMDb ratings, Rotten Tomatoes Tomatometer scores & IMDb IDs | Free key |
| **[AniList](https://anilist.co/)** | Anime metadata, seasons & artwork | Optional (public) |
| **[TVmaze](https://www.tvmaze.com/)** | Zero-key fallback for TV shows & episodes | Not required |
| **[OpenSubtitles.com](https://www.opensubtitles.com/)** | MovieHash-ranked multi-language subtitle search & auto-download | Free Consumer key |

<sub>*This product uses the TMDb API and TheTVDB API but is not endorsed or certified by TMDb or TheTVDB.*</sub>

---

MIT © 2026 — See [LICENSE](LICENSE) for full details.
