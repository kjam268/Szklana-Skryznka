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
    <img src="https://img.shields.io/badge/Release-v0.8.0-f97316?style=for-the-badge&logo=github&logoColor=white" alt="Latest Release" />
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
    <img src="https://img.shields.io/badge/License-MIT-22c55e?style=for-the-badge" alt="MIT License" />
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

1. **Indexes & Enriches** — Scans directories recursively, probes streams via FFprobe, deduplicates files, and fetches posters, backdrops, cast, synopses, IMDb/RT ratings, and subtitles from **TMDb**, **OMDb**, **TVmaze**, **Jikan/AniList**, and **OpenSubtitles**.
2. **Scores & Audits** — Runs background **EBU R128 loudness** and **frame blur/blockiness** analysis to compute a composite **Video Quality Score (VQS)** per file.
3. **Schedules** — Lets you build 7-day schedules manually via drag-and-drop in **The Grid**, apply reusable **Schedule Templates**, or auto-fill gaps using **Channel Profiles** (Classic Movie, Documentary, Anime, Educational, Mixed Family) with rotation and time-of-day rules.
4. **Broadcasts Live** — Synchronizes real-time linear playout across three simultaneous outputs:
   - **Control Room Monitor** (*On Air* view, muted by default)
   - **Dedicated TV Window** (*TvClient*, borderless/resizable secondary display window)
   - **Network Browser Player** (`http://127.0.0.1:8098/player`, powered by `hls.js` + live now-playing API)
5. **Stays Up to Date** — Built-in signed **Auto-Updater** for **macOS** (Apple Silicon & Intel) and **Windows** (NSIS/MSI) powered by GitHub Releases.

> **100% Local-First Privacy**: Your media files, SQLite database, playback history, and API keys never leave your machine. External APIs are completely optional.

---

## Key Capabilities

| Area | Highlights |
|---|---|
| **Live Broadcast Playout** | Wall-clock synchronized linear TV, Direct Hardware Playout + FFmpeg HLS transcoding (`Low` / `Standard` / `High` / `Passthrough`), live audio track switching, embedded + external SRT/VTT subtitles with ±250ms sync offset, SMPTE color bars on standby, multi-channel switching. |
| **The Grid (7-Day EPG)** | Rolling Monday–Sunday 07:00–07:00 broadcast timeline, 15-minute snap increments, smart overlap auto-resolution, conflict side-by-side layout, reusable **Schedule Templates**, slide-out Library drawer. |
| **Media Library & Scanner** | Live filesystem watcher (`notify`), automatic TV show season/episode grouping, 10 category tabs + advanced multi-facet filters (genre, year range, resolution, codec, quality score, subtitles, posters), bulk actions (re-scan, quality score, remove), OpenSubtitles search & download, custom poster picker. |
| **Quality & Analytics** | 2-phase background analysis queue (FFprobe metadata → EBU R128 + 10-keyframe blur/block sampling), 7-dimension VQS inspector, Most Played leaderboard, Library Health gauges, Duplicate Checksum/Title audit, Air History timeline, **Genre Affinity Heatmap** (7-day × top 15 genres). |
| **Discovery & Watchlist** | Offline 100k reference movie catalog, Genre Affinity suggestion engine weighted by your actual play counts, Acquisition Watchlist with one-click **Add to Schedule** once imported. |
| **Database Bulk Editor** | Embedded AG Grid spreadsheet with live SQLite autosave, quote-aware CSV import (UPSERT), and CSV export. |
| **Cross-Platform Auto-Updater** | Signed Tauri v2 updater (`tauri-plugin-updater`) checking GitHub Releases on launch & on demand in **Settings → About**, with progress indicator and one-click install & relaunch. |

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
| **Rust** | 1.77+ | Install via [rustup.rs](https://rustup.rs) |
| **FFmpeg & FFprobe** | 6.0+ | `brew install ffmpeg` (macOS) or `winget install Gyan.FFmpeg` (Windows) |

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

# 4. Run in development mode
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
│  Settings · TvClient · UpdateBanner · Zustand 5 Stores · Tauri Event Bus   │
└──────────────────────────────────┬─────────────────────────────────────────┘
                                   │ Tauri v2 IPC (60+ typed commands)
┌──────────────────────────────────▼─────────────────────────────────────────┐
│                       BACKEND (Rust + Tokio + Tauri 2)                     │
│  lib.rs          — App bootstrap, tray, FS watcher, background worker      │
│  commands.rs     — IPC handlers, HLS server (:8098), FFmpeg transcoder     │
│  scanner.rs      — Recursive scan, TMDb/OMDb/TVmaze/Jikan, deduplication   │
│  scheduler.rs    — 5 Channel Profiles, gap detection, rotation rules       │
│  playout.rs      — Real-time linear schedule state & millisecond offset    │
│  media_engine.rs — FFprobe JSON, EBU R128, blur/block metrics, VQS         │
│  db.rs           — SQLite WAL pool (sqlx 0.8), auto-migrations, 100k seed  │
└───────────────┬──────────────────┬─────────────────────────┬───────────────┘
                │                  │                         │
         SQLite (WAL)       FFmpeg / FFprobe        HTTP Server (:8098)
     szklana_skryznka.db   (Transcode + Probe)    /player · /hls · /api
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

## Releases & Auto-Updater

Releases are automated via [`.github/workflows/release.yml`](.github/workflows/release.yml). Pushing a tag matching `v*` (e.g. `git tag v0.8.1 && git push origin v0.8.1`) builds signed macOS (arm64 + x64) and Windows (x64) bundles, generates `latest.json`, and publishes a GitHub Release that installed apps automatically detect and install.

See the **[Technical Guide — Auto-Updater & Release Engineering](docs/TECHNICAL_GUIDE.md#11-auto-updater--release-engineering)** for signing key generation and GitHub Secrets setup.

---

## License

MIT © 2026 — See [LICENSE](LICENSE) for full details.
