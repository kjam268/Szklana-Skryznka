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
    <img src="https://img.shields.io/badge/Release-v0.9.0-f97316?style=for-the-badge&logo=github&logoColor=white" alt="Latest Release" />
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

1. **Indexes & Enriches First** — Recursively scans directories, deduplicates files, and prioritizes fast concurrent online metadata enrichment (4 workers × batches of 40) to fetch posters, backdrops, cast, directors, genres, synopses, IMDb/RT ratings, and subtitles from **TMDb** (v3 API Key or v4 Read Access Token), **OMDb**, **TVmaze**, **Jikan / AniList**, and **OpenSubtitles**.
2. **Scores & Modernizes Quietly in the Background** — Runs a low-resource 2-pass **Reference-Benchmarked Video Quality Score (0–100% VQS)** (Pass 1 instant `ffprobe` estimate → Pass 2 `-vn` EBU R128 loudness + 5 strategic keyframes) and automatically retires obsolete legacy video codecs (`MPEG-2`, `MPEG-4`, `Xvid`, `DivX`, `WMV`, `FLV`) to **10-bit AV1 (`libsvtav1`)** during idle time with tray-bar progress.
3. **Schedules** — Build 7-day schedules manually via drag-and-drop in **The Grid**, apply reusable **Schedule Templates**, or auto-fill gaps using **Channel Profiles** (Classic Movie, Documentary, Anime, Educational, Mixed Family) with rotation and time-of-day rules.
4. **Broadcasts Live Across 3 Synchronized Outputs** — Feeds all three outputs from a single real-time (`-re`) 2-second HLS broadcast pipeline with atomic playlist writes and automatic program-transition recovery:
   - **Control Room Monitor** (*On Air* view, muted by default, live-edge seeking)
   - **Dedicated TV Window** (*TvClient*, borderless/resizable secondary display window)
   - **Network / LAN Browser Player** (`http://<host-ip>:8098/player`, powered by `hls.js` + live now-playing API & LAN-ready posters)
5. **Celebrates Global Culture** — Includes **21 cultural celebration themes** from around the world (with automatic calendar detection, random selection on overlapping dates, cultural notes in **Settings → About**, a live preview dropdown, and a one-click **Hide Seasonal Themes** toggle).
6. **Stays Up to Date** — Built-in signed **Auto-Updater** for **macOS** (Apple Silicon & Intel) and **Windows** (NSIS/MSI) powered by GitHub Releases and Git-tag-bound versioning.

> **100% Local-First Privacy**: Your media files, SQLite database, playback history, and API keys stay strictly on your machine. External APIs are completely optional.

---

## Key Capabilities

| Area | Highlights |
|---|---|
| **3-Stream Synchronized Broadcast** | Real-time paced (`-re`) FFmpeg HLS pipeline (`Low` / `Standard` / `High` / `Passthrough`) with 2s keyframe-aligned segments, `temp_file` atomic manifests, bounded disk cleanup, live audio track switching, embedded + external SRT/VTT subtitles with ±250ms sync offset, SMPTE standby bars, multi-channel switching, and automatic reconnect across **On Air**, **TV Client**, and **Web/LAN Player**. |
| **4-Stage Priority Background Engine** | **Stage 0:** Concurrent online metadata backfill (posters, synopses, ratings, genres, credits) → **Stage 1:** Pass 1 `ffprobe` metadata → **Stage 2:** Pass 2 low-resource EBU R128 loudness + 5-keyframe sharpness scoring → **Stage 3 (Idle):** Automated legacy-codec → 10-bit AV1 (`libsvtav1`) conversion with tray-only progress & instant yield whenever live playback or scans begin. |
| **Unified 0–100% Quality Scoring (VQS)** | Benchmarked against a 4K 10-bit HDR + lossless surround reference (Video 75% + Audio 25%). **Pass 1** displays a transparent dashed tier-colored badge; **Pass 2** upgrades to a solid 7-tier color-scaled badge with a clean **Video Score / Audio Score** hover tooltip. |
| **The Grid (7-Day EPG)** | Rolling Monday–Sunday 07:00–07:00 broadcast timeline, 15-minute snap increments, smart overlap auto-resolution, conflict side-by-side layout, reusable **Schedule Templates**, slide-out Library drawer. |
| **Media Library & Scanner** | Live filesystem watcher (`notify`), automatic TV show season/episode grouping, 10 category tabs + multi-facet filters (genre, year range, resolution, codec, quality score, subtitles, posters), bulk actions with inline WKWebView-safe confirmations, OpenSubtitles search & download, custom poster picker. |
| **21 Global Cultural Themes** | Automatic calendar-driven studio palettes spanning all 12 months and continents (Chinese New Year, Holi, Eid al-Fitr, Nowruz, Hanami, Songkran, Vesak Poya, Noc Kupały / Midsummer, Inti Raymi, Matariki, Bastille Day, Obon, Enkutatash, Mid-Autumn / Chuseok, Kukur Tihar, Diwali, Día de los Muertos, Thanksgiving, Hanukkah, Christmas, Kwanzaa). Random selection on overlapping dates, cultural overview in **Settings → About**, preview dropdown + `◀`/`▶` stepper, and **Hide Seasonal Themes** toggle in **Settings → Appearance**. |
| **Settings & API Diagnostics** | Backend-powered **TEST** button for all 4 integrations (TMDb v3/v4 auto-detect, OMDb, AniList, OpenSubtitles), credential format tooltips, granular 4-target inline database purge, and Git-bound version display (`vX.Y.Z (<sha>)`). |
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

## Keyboard Shortcuts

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

- **Continuous Integration ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)):** Runs on every push/PR to `main` on `ubuntu-latest` — TypeScript typecheck, Vite production build, `npm audit`, `cargo test --lib`, `cargo clippy --all-targets`, and `cargo audit` (with documented upstream waivers in [`.cargo/audit.toml`](Szklana%20Skryznka/src-tauri/.cargo/audit.toml)).
- **Automated Releases ([`.github/workflows/release.yml`](.github/workflows/release.yml)):** Pushing a tag matching `v*` (e.g. `git tag v0.9.1 && git push origin v0.9.1`) automatically syncs `package.json`, `tauri.conf.json`, and `Cargo.toml` to the Git tag, builds signed macOS (arm64 + x64) and Windows (x64) bundles, generates `latest.json`, and publishes a GitHub Release that installed apps detect and install automatically.
- **Documentation Website ([`.github/workflows/pages.yml`](.github/workflows/pages.yml)):** Deploys [`docs/`](docs/) to GitHub Pages automatically.

See the **[Technical Guide — Auto-Updater & Release Engineering](docs/TECHNICAL_GUIDE.md#11-auto-updater--release-engineering)** for signing key generation and GitHub Secrets setup.

---

## License

MIT © 2026 — See [LICENSE](LICENSE) for full details.
