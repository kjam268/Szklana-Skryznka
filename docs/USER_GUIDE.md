# Szklana Skryznka — Exhaustive User Guide

> **Version:** 0.9.6 · **Platforms:** macOS (Apple Silicon & Intel) & Windows (x64)  
> **Website:** https://kjam268.github.io/Szklana-Skryznka/ · **Technical Guide:** [TECHNICAL_GUIDE.md](TECHNICAL_GUIDE.md)

---

## Table of Contents

1. [Introduction & Core Concepts](#1-introduction--core-concepts)
2. [Installation & First Launch](#2-installation--first-launch)
3. [Initial Setup Checklist](#3-initial-setup-checklist)
4. [Navigation & Interface Layout](#4-navigation--interface-layout)
5. [On Air — Control Room & Live Playout](#5-on-air--control-room--live-playout)
6. [TV Window & Browser Player](#6-tv-window--browser-player)
7. [The Grid — 7-Day Broadcast Schedule Editor](#7-the-grid--7-day-broadcast-schedule-editor)
8. [Schedule Templates & Channel Profiles](#8-schedule-templates--channel-profiles)
9. [The Library — Media Asset Manager](#9-the-library--media-asset-manager)
10. [Quality Scoring & Ratings Guide](#10-quality-scoring--ratings-guide)
11. [Database Viewer — Bulk Metadata Spreadsheet](#11-database-viewer--bulk-metadata-spreadsheet)
12. [Statistics — Analytics, Health & Genre Heatmap](#12-statistics--analytics-health--genre-heatmap)
13. [Smart Suggestions & Acquisition Watchlist](#13-smart-suggestions--acquisition-watchlist)
14. [Settings & Integrations](#14-settings--integrations)
15. [System Tray & Background Automation](#15-system-tray--background-automation)
16. [Auto-Updates (macOS & Windows)](#16-auto-updates-macos--windows)
17. [Complete Keyboard Shortcuts Reference](#17-complete-keyboard-shortcuts-reference)
18. [Troubleshooting & FAQ](#18-troubleshooting--faq)

---

## 1. Introduction & Core Concepts

**Szklana Skryznka** (*Polish for "Glass Box"*) transforms your local video and audio files into a **real, linear television station**. Unlike on-demand players (VLC, Plex, Jellyfin) where you pick a file to start at `00:00:00`, Szklana Skryznka runs on a **broadcast clock**:

- Every **Channel** has a continuous timeline of **Schedule Entries**.
- At any moment in time, the **Playout Engine** knows *which* program is currently on air and *exactly how many milliseconds* into that program the broadcast is.
- When you open the **On Air** monitor, the **TV Window**, or the **Browser Player**, you tune into the live stream at its real-time broadcast offset — just like turning on a television.
- Everything runs **100% locally** on your machine. Your media files, SQLite database, and viewing history are never uploaded anywhere.

### Key Terminology

| Term | Meaning |
|---|---|
| **Channel** | An independent TV feed (e.g., *Channel 1*, *Late Night Cinema*, *Anime Club*) with its own profile and schedule. |
| **Channel Profile** | A rule preset (Classic Movie, Documentary, Anime, Educational, Mixed Family) that controls auto-scheduling preferences, horror curfews, and documentary hours. |
| **Media Item** | A logical title in your catalog (e.g., *Blade Runner 2049*, *Cowboy Bebop - S01E01*). |
| **Media File** | A physical file on disk attached to a Media Item, with probed codec, resolution, loudness, and Video Quality Score (VQS). |
| **Schedule Entry** | A scheduled airing of a Media Item on a Channel between a `start_time` and `end_time`. |
| **Schedule Template** | A reusable daily blueprint of time blocks (e.g., 19:00 Movie, 21:30 Documentary) that can be applied to any channel in one click. |
| **Watched Folder** | A directory monitored continuously for added or removed media files. |

---

## 2. Installation & First Launch

### macOS Installation
1. Download the latest `.dmg` installer from [GitHub Releases](https://github.com/kjam268/Szklana-Skryznka/releases/latest) (choose `aarch64` for Apple Silicon M1–M4 or `x64` for Intel Macs).
2. Open the `.dmg` and drag **Szklana Skryznka** into `/Applications`.
3. Launch the app. If macOS Gatekeeper prompts on first launch, right-click the app → **Open** → **Open**.
4. Grant access when macOS asks for permission to read your Movies/External Drives folders.

### Windows Installation
1. Download the latest `.exe` (NSIS installer) or `.msi` package from [GitHub Releases](https://github.com/kjam268/Szklana-Skryznka/releases/latest).
2. Run the installer and follow the setup wizard.
3. Launch **Szklana Skryznka** from the Start Menu.
4. If Windows Defender SmartScreen displays a prompt for an unsigned publisher, click **More info** → **Run anyway**.

### First Launch Experience
- On launch, the **Splash Screen** runs boot diagnostics while initializing the embedded SQLite database, running schema migrations, seeding the offline 100,000-title reference catalog, and starting the local HLS HTTP server on port `8098`.
- Once ready, you land on the **On Air** control room.
- Closing the main window (`Cmd+W` / red close button) **minimizes the app to the system tray / menu bar** so background scans and live broadcasts stay alive. Closing the **TV Window** destroys it immediately so audio stops right away.

---

## 3. Initial Setup Checklist

Follow these 5 steps to go from fresh install to a live broadcasting station in under 3 minutes:

1. **Configure Metadata API Keys (Optional but Recommended)**
   - Open **Settings → METADATA APIS**.
   - Paste your free **TMDb API Key** (v3 key or v4 Bearer token) and click **TEST** → **SAVE**.
   - Optionally add **OMDb** (IMDb & Rotten Tomatoes scores), **TheTVDB v4** (documentaries, TV series & specials), **AniList** (anime), **OpenSubtitles** (one-click subtitle downloads), or plug in **any custom HTTPS JSON database** via the built-in **Custom Metadata Databases** builder (with starter presets, tooltips, 60-second tutorial, and live query tester).
2. **Choose Broadcast Defaults**
   - Open **Settings → BROADCAST**.
   - Select your **HLS Transcode Quality** (`Standard` 1080p 3 Mbps is recommended for most machines; use `Low` on older hardware or `Passthrough` for native H.264/MP4 files).
   - Set your **Default Audio Language** and **Default Subtitle Language**.
3. **Scan Your First Media Folder**
   - Go to **The Library** (film icon in the sidebar).
   - Click the folder icon next to the path input to choose your Movies / TV Shows directory, then click **SCAN LIBRARY**.
   - The folder is automatically registered as a **Watched Folder** for future live updates.
4. **Build Your Schedule**
   - Go to **The Grid** (calendar icon).
   - Click **LIBRARY** (or press `L`) to slide out your collection and drag items onto time slots, **or** click **TEMPLATES** to create and apply a reusable block template.
5. **Go On Air**
   - Return to **On Air** (TV icon).
   - Your currently scheduled program starts playing automatically in the Control Room monitor (muted by default).
   - Click **GO TO TV** for a dedicated viewing window, or click the external-link button next to `:8098/player` to watch in any browser.

---

## 4. Navigation & Interface Layout

The collapsible **Sidebar** on the left expands on hover and contains 8 primary workspaces:

| Icon | Workspace | Purpose |
|---|---|---|
| TV | **Szklana Skryznka (On Air)** | Live broadcast control room, channel switcher, monitor, and today's lineup inspector. |
| Film | **The Library** | Browse, search, filter, edit, scan, and enrich all media assets. |
| Calendar | **The Grid** | 7-day drag-and-drop broadcast schedule editor and Templates panel. |
| Database | **Database Viewer** | AG Grid spreadsheet editor for bulk metadata edits and CSV import/export. |
| Bar Chart | **Statistics** | Play leaderboards, metadata health gauges, duplicate audit, air history, and genre heatmap. |
| Lightbulb | **Smart Suggestions** | Genre-affinity movie discovery engine backed by the 100k reference database. |
| Bookmark | **Watchlist** | Track titles you plan to acquire and schedule them once imported. |
| Gear | **Settings** | API keys, HLS quality, default languages, watched folders, database purge, and software updates. |

At the bottom of the sidebar, status LEDs show live **TMDb** and **OMDb** connectivity (`Green` = Connected, `Amber` = Checking / Partial, `Red` = Disconnected / Unconfigured).

---

## 5. On Air — Control Room & Live Playout

The **On Air** screen is your master broadcast control room.

### Top Bar Controls
- **ON AIR Indicator**: Pulses orange while the broadcast engine is active.
- **Channel Switcher**: Click the active channel name to switch between channels, delete custom channels (the default channel is protected), or click **+ NEW CHANNEL** to create a new channel with a chosen **Channel Profile**.
- **GO TO TV**: Opens (or focuses and switches channel on) the dedicated **TV Window** (`TvClient`).
- **Browser Player Bar (`:8098/player`)**:
  - **COPY**: Copies `http://127.0.0.1:8098/player` to your clipboard.
  - **Open Icon**: Launches the live browser player directly in your default web browser.
- **SCHEDULER**: Jumps straight to **The Grid**.
- **Master Clock**: 24-hour synchronized station clock.

### Control Room Video Monitor
- **Muted by Default**: The control-room monitor starts muted so audio comes cleanly from your **TV Window** or **Browser Player** without echo. Press `Space` or click the speaker icon to unmute/mute the monitor.
- **Playout Modes**:
  - **Direct Hardware Playout** (cyan badge): Used automatically for natively WebKit-playable containers (`.mp4`, `.m4v`, `.mov`, `.mp3`, `.aac`, `.wav`, `.m4a`).
  - **HLS Transcode** (purple badge): Automatically invokes FFmpeg for `.mkv`, `.avi`, `.webm`, `.ts`, or when direct playout falls back, streaming HLS segments over `http://127.0.0.1:8098/hls/stream.m3u8`.
- **Hover Controls**:
  - **Audio Track Selector** (`A` key): Lists all probed audio streams with language, channel layout (`Stereo`, `5.1`, `7.1`), and codec. Switching tracks mid-HLS stream restarts FFmpeg cleanly on the newly selected audio stream.
  - **Subtitle Selector & Confidence-Gated Auto-Sync** (`S` key): Lists both external `.srt`/`.vtt` files and embedded subtitle tracks inside `.mkv`/`.mp4` containers. Switching tracks automatically runs **Confidence-Gated Auto-Sync** (embedded MKV = `0 ms`, cached DB offset, Tier 1 embedded reference-track cross-correlation, or Tier 2 offline FFmpeg audio speech-activity correlation) and persists both auto-synced and manual **−250ms / 0ms / +250ms** offsets across On Air, TV Window, and the Browser Player.
  - **SYNC**: Forces an immediate seek/re-sync to the exact wall-clock schedule position.
  - **Fullscreen**: Expands the studio monitor to fullscreen.
  - **Pause Monitor (Stop Icon)**: Pauses *only* the local control-room preview element without stopping the shared HLS broadcast — your TV Window and Browser Player continue uninterrupted!
- **Standby Screen**: When no program is scheduled at the current time, the monitor displays classic **SMPTE Color Bars** and a countdown to the next scheduled program.
- **Tab Switching Continuity**: Navigating to Library, Grid, or Settings does **not** interrupt the live HLS transcoder.

### Telemetry & Today's Lineup
- **Now Playing Telemetry**: Displays live elapsed time, percentage complete, remaining countdown, quick audio/subtitle pickers, and the **Next Program** indicator.
- **Schedule Lineup (Today)**: Lists every program scheduled between `00:00` and `23:59` today. Click or hover any entry to inspect its poster, airtime, duration, audio tracks, and subtitles in the **Program Inspector** card below.
- **Confirmed Play Counting**: After 60 seconds of continuous playback of a program, the station records a confirmed play in `playback_history` and increments `play_count` (deduplicated across windows so opening both On Air and TV Window never double-counts).

---

## 6. TV Window & Browser Player

### Dedicated TV Window (`TvClient`)
- Launched via **GO TO TV** on the On Air page.
- Automatically tunes to your currently active channel and follows channel changes when you click **GO TO TV** again.
- Shares the same unified cinematic hover overlay as the Browser Player: auto-hides after **5 seconds** of mouse inactivity (cursor hidden), dismisses on click-outside, displays a **2-minute movie intro card** (title, year, director, synopsis) when a program starts, and provides Audio Language, Subtitle Track (including embedded MKV & formatted `<i>`/`<b>`/`<u>`/`<font>` tags), Pause/Resume, and Fullscreen controls.
- Closing the TV Window immediately destroys it and stops its audio.

### Browser Player (`http://127.0.0.1:8098/player` or `http://<LAN-IP>:8098/player`)
- Accessible from Chrome, Safari, Firefox, Edge, or any browser on your local network.
- **100% offline-capable**: serves locally bundled `hls.min.js` (`/assets/hls.min.js`, with Safari native HLS fallback), strict `Content-Security-Policy`, and live celebration favicon (`/api/favicon`).
- Features a centered, classy unmute prompt localized to your chosen UI language (**English / Français**), 5-second auto-hiding controls, click-outside dismissal, Audio Language & Subtitle popups, and a 2-minute movie intro card.
- Polls `/api/now-playing` every 30 seconds to display live poster art, title, director, synopsis, and "Up Next" info.

---

## 7. The Grid — 7-Day Broadcast Schedule Editor

**The Grid** is a visual weekly Electronic Program Guide (EPG) organized as **7 columns (Monday–Sunday)** × **48 half-hour slots per day** running from **07:00 to 07:00 the next morning**.

### Time-of-Day Color Coding
| Time Window | Color Theme |
|---|---|
| `07:00 – 12:00` | Emerald (Morning) |
| `12:00 – 17:00` | Amber (Afternoon) |
| `17:00 – 22:00` | Rose (Prime Time) |
| `22:00 – 07:00` | Indigo (Late Night) |

### Scheduling Operations
- **Open Library Drawer**: Click **LIBRARY**, press `L`, or hover the right edge of the window.
- **Drag & Drop to Schedule**: Drag any movie, documentary, or TV episode from the Library drawer onto any grid cell.
  - Hovering the **top half** of a 30-minute cell schedules on the `:00` / `:30` mark.
  - Hovering the **bottom half** schedules on the `:15` / `:45` mark (15-minute precision).
  - A pulsing **Ghost Card Preview** shows the exact start/end times and duration block before you drop.
- **Overnight Multi-Day Rollover**: Programs extending past the `06:30 / 07:00` broadcast-day boundary automatically render on both days — showing **`CONT. NEXT DAY →`** at the bottom of the starting day and **`↳ CONT. FROM PREV DAY`** across the appropriate morning slots of the following day, with full overlap protection on both days.
- **Smart Conflict Auto-Resolution**: If you drop an item onto a time slot that overlaps an earlier program, The Grid automatically snaps your drop to start right when that earlier program ends.
- **Move Scheduled Cards**: Drag any existing card on the grid to a new time slot or day.
- **Conflict Layout**: If two programs genuinely overlap, they render side-by-side with a dashed red border so you can spot and resolve overlaps immediately.
- **Delete Entry**: Click the `×` button in the top-right corner of any scheduled card.
- **Week Navigation**: Use `←` / `→` arrows or click **THIS WEEK** (`T` key). If you have multiple channels, switch channels using the dropdown in the top bar.

---

## 8. Schedule Templates & Channel Profiles

### Schedule Templates
Click **TEMPLATES** in The Grid to open the Templates side panel:
1. Click **+ NEW** to create a template.
2. Enter a **Template Name** and optional **Description**.
3. Add one or more **Time Blocks**, specifying:
   - **Start Time (`HH:MM`)** offset from the start of the day
   - **Duration (`HH:MM`)**
   - **Media Type Filter** (`Any type`, `Movie`, `Episode`, `Documentary`)
4. Click **CREATE**.
5. Click **APPLY** on any template to automatically fill unoccupied slots on the active channel using the least-played matching items in your library. The Grid refreshes immediately.

### Channel Profiles
When creating a channel or running automated scheduling, five built-in profiles govern content selection:

| Profile | Preferred Types | Target Genres | Time Rules |
|---|---|---|---|
| **Classic Movie Channel** | Movie | Drama 40%, Comedy 30%, Action 20% | No horror before 20:00 |
| **Documentary Channel** | Documentary, Educational | Science 40%, History 30%, Nature 30% | Documentaries allowed 24/7 |
| **Anime Channel** | Anime, Episode | Fantasy 40%, Action 30%, Sci-Fi 30% | No horror before 22:00 |
| **Educational Channel** | Educational, Documentary | Science 50%, Technology 30%, Math 20% | Strictly educational 08:00–16:00 |
| **Mixed Family Channel** | Movie, TVShow, Episode, Documentary | Adventure 40%, Family 30%, Comedy 30% | No horror before 19:00; Docs after 22:00; Educational 09:00–12:00 |

Auto-scheduling also inserts a **StationID** every 30 minutes and a **Bumper** before feature movies (if such items exist in your library) and enforces rotation cooldowns (30 days for Movies, 7 days for Episodes).

---

## 9. The Library — Media Asset Manager

### Scanning & Filename Conventions
Supported video formats: `.mp4`, `.mkv`, `.avi`, `.mov`, `.webm`.  
Supported external subtitles: `.srt`, `.ass`, `.vtt` (auto-associated when placed alongside a video with a matching filename prefix).

The scanner infers media types from filenames automatically:
- **TV Episodes**: Standard `S01E01` or `1x01` patterns (e.g., `Severance.S01E01.Good.News.About.Hell.1080p.mkv`) are grouped automatically into **Show → Season → Episode** folders.
- **Station Assets**: Filenames containing `bumper`, `stationid` / `station_id`, `trailer`, `commercial`, `documentary`, `educational`, `anime`, or `musicvideo` are tagged accordingly.
- **Shorts**: Any file with a probed duration under 30 minutes (`< 1800s`) is automatically tagged `Shorts` and stripped of the `Movie` tag.

### Browsing, Filtering & Sorting
- **Customizable Category Tabs & Red `Troubled` Tab**: Built-in tabs (`All`, `Movie`, `TV show`, `Documentary`, `Animation`, `Shorts`, `Favorites`, `Kids`, `Classic`, `Not Found`) can be shown, hidden, renamed, or extended with custom rules (tags, genres, max duration) in **Settings → Library & DB**. Whenever any media item has 0 duration, a missing/0-byte file, or a 0% verified quality score, a red **`TROUBLED (N)`** tab appears automatically and disappears as soon as all issues are resolved.
- **Automatic Media Renaming & Offline Mode**: In **Settings → Library & DB**, standardize filenames on disk using presets (`Plex / Jellyfin`, `Broadcast Archive`, `Clean Dots`, `Type + Title`) or custom tokens with a live dry-run **Preview** (automatically renaming co-located `.srt`/`.vtt` subtitles), cache all remote artwork locally, and toggle **Offline / Air-Gapped Mode** for 100% internet-free operation.
- **Advanced Filter Panel** (click **FILTERS**):
  - Multi-select **Genres**, **Resolutions** (`4K`, `1080p`, `720p`, `SD`), and **Codecs** (`H.265`, `H.264`, `AV1`, `VP9`, `Other`)
  - **Year Range** sliders
  - **Minimum Quality Score** threshold
  - Toggles for **Has Subtitles** and **Has Poster**
  - Press `Esc` at any time to clear search and all filters.
- **Sorting**: Alphabetical, Quality Score, IMDb Score, Rotten Tomatoes, Duration, Release Date (ascending or descending).

### Bulk Actions
Click **SELECT** to enter multi-select mode, pick items, and run batch operations with live progress:
- **Re-scan Metadata**: Re-fetches online metadata from TMDb/OMDb/TVmaze/Jikan.
- **Quality Score**: Enqueues files into the deep FFmpeg analysis queue.
- **Remove**: Deletes selected items from the SQLite catalog (your physical files on disk are **never** deleted).

### Item Detail & Inspector Modal
Click any card to open its full inspector:
- Edit title, original title, year, runtime, synopsis, genres, tags, directors, cast, IMDb/RT scores, and poster/backdrop paths.
- Click **Upload Custom Poster** to copy any local `.jpg`/`.png`/`.webp` into the app's poster cache.
- Click **Refresh Online Metadata** (optionally with a manual search override title if the filename didn't match).
- **Subtitles**: Import a local `.srt`/`.vtt`/`.ass` file via Finder/Explorer, or click **Search OpenSubtitles** to find and download subtitles directly beside your video file.
- **Video Quality Score (VQS) Breakdown**: View overall score, 7 sub-scores (Visual, Audio, Encoding, Container, Integrity, Compatibility, Archival), specific penalty deductions, and upgrade recommendations.

---

## 10. Quality Scoring & Ratings Guide

Szklana Skryznka evaluates every video file in your library against a **Reference Mastering Benchmark (`100%`)** — equivalent to a 4K UHD Blu-ray remux (`2160p` 10-bit HDR HEVC/AV1 at transparency bitrate + Lossless 7.1/Atmos audio in MKV/MP4).

### Two-Pass Low-Resource Pipeline
To keep your computer fast and quiet even when importing thousands of files, scoring runs in two passes using the **exact same 0–100% benchmark formula**:

1. **Pass 1 — Quick Estimate (`~XX%`, dashed badge)**: Runs `ffprobe` on container/stream headers (~10 ms/file, zero video decoding) so every card immediately displays a preliminary quality percentage.
2. **Pass 2 — Deep Verification (`XX%`, solid badge)**: Runs quietly in the background at low OS priority (`nice 15` / Below Normal, single-threaded) and automatically yields whenever a live HLS broadcast is transcoding:
   - Measures **EBU R128 integrated loudness** (`-vn` audio-only, 6s sampled at 30% into the file).
   - Samples **5 strategic keyframes** (`15%, 35%, 50%, 70%, 85%`) for sharpness (`blurdetect`) and compression macroblocking (`blockdetect`) with thermal breathers between frames.

### How the 0–100% Score Is Calculated

| Dimension | Weight | What It Measures |
|---|---|---|
| **Visual Quality** | **30%** | Resolution (`4K` / `1080p` / `720p` / `SD`), codec-normalized bitrate transparency, 10-bit/HDR color, frame rate, blended with Pass 2 frame sharpness/blockiness (`75% technical + 25% visual`). |
| **Audio Quality** | **25%** | Codec tier (`TrueHD`/`DTS-HD`/`FLAC`/`PCM` > `EAC3`/`DTS`/`Opus` > `AAC`/`AC3` > `MP3`), channel layout (`7.1` / `5.1` / `Stereo` / `Mono`), sample rate (`96 kHz` / `48 kHz` / `44.1 kHz`), and EBU R128 loudness health (`-26` to `-14 LUFS`). |
| **Encoding Quality** | **15%** | Codec generation & profile (`AV1` / `HEVC 10-bit` > `HEVC 8-bit` / `VP9` > `H.264 High` > legacy `MPEG-4`/`Xvid`), with bitrate-starvation deductions. |
| **Container Quality** | **10%** | Modern `.mkv`/`.mp4`/`.m4v` vs legacy `.avi`/`.wmv`/`.flv`, plus bonuses for embedded subtitles and multi-track audio. |
| **Compatibility** | **10%** | Direct hardware playout readiness vs HLS transcode requirement. |
| **Integrity** | **5%** | Valid duration, non-zero dimensions, and intact audio/video streams. |
| **Archival Quality** | **5%** | Lossless audio, 10-bit/HDR video, archival container, and multi-track/subtitle completeness. |

### Quality Badge Color Scale

| Score | Qualitative Tier | Badge Color |
|---|---|---|
| `95% – 100%` | **Reference Quality** | Cyan Glow |
| `85% – 94%` | **Excellent** | Emerald |
| `75% – 84%` | **Very Good** | Lime |
| `62% – 74%` | **Good** | Yellow |
| `48% – 61%` | **Fair** | Orange |
| `30% – 47%` | **Poor** | Rose |
| `< 30%` | **Critically Deficient** | Deep Red |

### Content Ratings (IMDb, Rotten Tomatoes, TMDb)
- **With OMDb API Key**: Real **IMDb** scores and **Rotten Tomatoes** percentages are fetched directly from OMDb.
- **Without OMDb**: The base rating comes from **TMDb** `vote_average` (or TVmaze / Jikan for series/anime), and the Rotten Tomatoes indicator is approximated from the TMDb score (`rating × 10%`).

---

## 11. Database Viewer — Bulk Metadata Spreadsheet

Powered by **AG Grid**, the Database Viewer exposes your entire catalog in an interactive spreadsheet:
- **Live Autosave**: Double-click any editable cell (`LIBRARY TITLE`, `TYPE`, `YEAR`, `RUNTIME (SEC)`, `IMDb SCORE`, `RT SCORE`, `GENRES`, `TAGS`, `POSTER PATH/URL`) to edit and immediately persist to SQLite.
- **Technical Columns** (read-only): Checksum, Video/Audio Codecs, Resolution, Duration, Bitrate, Frame Rate, Audio Channels/Language/Tracks, Embedded Subtitles, Color Space/Transfer/Primaries, Profile/Level, Sample Rate, EBU R128 Loudness (LUFS), VMAF Score, Quality Score, and Play Count.
- **EXPORT TO CSV**: Downloads a CSV snapshot of your catalog.
- **IMPORT METADATA**: Imports a CSV file using quote-aware parsing and UPSERT logic (updates existing `item_*` IDs and inserts new records).

---

## 12. Statistics — Analytics, Health & Genre Heatmap

Four top KPI cards summarize **Total Broadcast Plays**, **Catalog Runtime** (hours & days), **Indexed Assets**, and **Station Health Index**.

Five sub-tabs provide deep visibility:
1. **BROADCAST STATS**: Top 10 most-played titles ranked by confirmed airplay count and total hours on air.
2. **HEALTH METRICS**: Coverage gauges for Posters, Backdrops, Synopses, English Subtitles, and French Subtitles.
3. **INTEGRITY AUDIT**: Lists exact duplicate files (matching checksums) and duplicate title cards requiring review.
4. **AIR HISTORY**: Chronological broadcast log of the last 200 confirmed airings with channel name, timestamp, and duration aired.
5. **GENRE HEATMAP**: A 7-day (`MON`–`SUN`) × top 15 genres matrix showing how your station's programming distributes across the week.

---

## 13. Smart Suggestions & Acquisition Watchlist

### Smart Suggestions
- Queries the offline **100,000-title reference database** (`all_movies`) excluding titles you already own.
- **Genre Affinity Engine**: Inspects your most-played genres from `media_genres` × `play_count` and boosts matching recommendations with a `★ Affinity` badge.
- Adjust the **Minimum Rating** slider (`7.5` – `10.0`) and click **REFRESH** to explore new batches.
- Click **ADD TO WATCHLIST** to bookmark titles for acquisition.

### Acquisition Watchlist
- Displays every bookmarked movie with poster, rating, director, synopsis, and date saved.
- Once you've acquired and scanned a movie into your Library, click **ADD TO SCHEDULE** directly on its Watchlist card — Szklana Skryznka finds the next open slot on your active channel and schedules it automatically!

---

## 14. Settings & Integrations

Open **Settings** from the sidebar (6 tabs):

| Tab | Options |
|---|---|
| **API KEYS** | Configure, save, and live-**TEST** **TMDb** (v3 API Key or v4 Read Access Token, auto-detected), **OMDb**, **AniList** (optional), and **OpenSubtitles** API keys with inline format tooltips. Click **GET KEY** to open each provider's signup page. |
| **BROADCAST** | Choose **HLS Transcode Quality** (`Low` 720p 1.5 Mbps, `Standard` 1080p 3.2 Mbps, `High` 1080p 6 Mbps, `Passthrough` direct stream copy), **Default Subtitle Language**, **Default Audio Language**, and global **Subtitle Appearance** (size, bottom/top position, text color, background box toggle, with live preview applied across On Air, TV Window, and Browser Player). |
| **APPEARANCE** | Switch **Interface Language** (**English / Français** — updates both the desktop app and Browser Player) and toggle **Global Cultural Seasonal Themes** (`AUTO (CALENDAR)` vs `NORMAL STUDIO ONLY` to hide seasonal artwork/icons). |
| **SHORTCUTS** | View and **rebind any keyboard shortcut** across On Air, The Grid, and General by clicking a key badge and pressing a new key, or click **RESET TO DEFAULTS**. |
| **LIBRARY & DB** | Add (**+ ADD FOLDER**), trigger (**SCAN ALL NOW**), or remove **Watched & Auto-Scanned Directories** (automatically scanned on app startup and monitored live by the OS filesystem watcher), or use the **Danger Zone** inline 4-target database purge (`PURGE LIBRARY`, `PURGE SCHEDULES`, `ALL (KEEP SETTINGS)`, `FULL RESET`). |
| **ABOUT** | View Git-bound application version (`v0.9.6`), check/install **Software Updates**, and — whenever a cultural celebration theme is active — read the expanded cultural essay with curated movies, series, books, and clickable reference sources on the right-hand card. |

---

## 15. System Tray & Background Automation

Szklana Skryznka installs a native **System Tray / macOS Menu Bar** icon (which also switches to the celebration's full-theme logo during active cultural holidays, alongside the Dock/Alt-Tab icon and favicon) showing real-time station telemetry:
- Current 5-stage worker status (`Idle`, `Stage 0: Refreshing metadata`, `Stage 1: Phase 1`, `Stage 2: Scoring`, `Stage 3: Opt-in AV1 Encoding`, `Stage 4: Fetching EN/FR Subtitles`) with a live Unicode progress bar.
- Watched library path(s) (auto-scanned on startup + monitored live by the OS watcher).
- API key status for TMDb, AniList, and OMDb.
- **Pause Background Scans** checkbox (Low Resource Mode — pauses background analysis while you game or work).
- **Recent Analyses** submenu — click any of the 3 most recently scored titles to jump straight to it in the app.
- **Open Szklana Skryznka** / **Quit** (cleanly terminates all FFmpeg processes).

---

## 16. Auto-Updates (macOS & Windows)

Szklana Skryznka includes a cryptographically signed **Auto-Updater**:
- **Automatic Check**: Shortly after launch, the app silently checks GitHub Releases (`latest.json`) for a newer version.
- **Update Banner**: If a new release is available, a non-intrusive cyan banner appears at the top of the app showing the new version number and release notes.
- **One-Click Install**: Click **UPDATE & RELAUNCH** to download the verified update package (with a live percentage progress bar), install it automatically, and restart the app.
- **Manual Check**: Go to **Settings → ABOUT → Check for Updates** at any time.
- **Offline Safe**: If you are offline or behind a firewall, the update check fails silently without interrupting broadcast operations.

---

## 17. Complete Keyboard Shortcuts Reference

All shortcuts are **customizable in Settings → Shortcuts** and automatically disabled whenever your cursor is focused inside a text input, textarea, or select dropdown.

| Default Key | Context | Action |
|---|---|---|
| `?` | Global | Open / close Keyboard Shortcuts cheatsheet |
| `Esc` | Global | Close cheatsheet or item detail modal |
| `Esc` | The Library | Clear search query and all active filters |
| `Space` | On Air | Toggle control-room monitor mute |
| `S` | On Air | Cycle through subtitle tracks (including Off) |
| `A` | On Air | Cycle through audio tracks |
| `←` | The Grid | Navigate to previous week |
| `→` | The Grid | Navigate to next week |
| `T` | The Grid | Jump back to current week |
| `L` | The Grid | Toggle Library slide-out drawer |

---

## 18. Troubleshooting & FAQ

### Video shows "Initializing Live Broadcast Feed..." indefinitely
- Verify FFmpeg is installed (`ffmpeg -version` in Terminal / PowerShell) or bundled in `src-tauri/binaries/`.
- Check **Settings → BROADCAST**: if you selected `Passthrough` on an H.265/HEVC or AV1 MKV file, switch to `Standard` so FFmpeg transcodes to browser-compatible H.264.
- Check the FFmpeg error log at `<AppData>/hls_out/ffmpeg_stderr.log`.

### Audio plays twice (echo)
- The **On Air** monitor starts muted by default so audio plays only from the **TV Window** or **Browser Player**. If you unmuted the On Air monitor while the TV Window is also open, press `Space` on On Air to mute the control-room monitor.

### Posters aren't loading after scanning
- Ensure you have a valid **TMDb API Key** saved in **Settings → METADATA APIS** and click **TEST** to verify a green checkmark.
- Select affected items in **The Library** (via **SELECT** mode) and run **Re-scan Metadata**.

### Where is my database stored?
- **macOS**: `~/Library/Application Support/com.george.szklana-skryznka/szklana_skryznka.db`
- **Windows**: `%APPDATA%\com.george.szklana-skryznka\szklana_skryznka.db`

### Does deleting an item in The Library delete my video file?
- **No.** Deleting an item or purging the database only removes records from SQLite. Szklana Skryznka never deletes or modifies your source video files on disk.
