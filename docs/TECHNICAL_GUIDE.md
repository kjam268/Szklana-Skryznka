# Szklana Skryznka — Exhaustive Technical Guide

> **Version:** 0.9.6 · **Architecture:** Tauri 2 (Rust 2021) + React 19 + TypeScript 5.8 + SQLite (`sqlx 0.8`) + Async Tokio + FFmpeg  
> **Website:** https://kjam268.github.io/Szklana-Skryznka/ · **User Guide:** [USER_GUIDE.md](USER_GUIDE.md)

---

## Table of Contents

1. [System Architecture & Runtime Topology](#1-system-architecture--runtime-topology)
2. [Repository & Module Layout](#2-repository--module-layout)
3. [Rust Backend Deep Dive](#3-rust-backend-deep-dive)
4. [SQLite Database Schema & Migrations](#4-sqlite-database-schema--migrations)
5. [Complete Tauri IPC Command Reference (60+ Commands)](#5-complete-tauri-ipc-command-reference-60-commands)
6. [Tauri Event Bus Reference](#6-tauri-event-bus-reference)
7. [HLS Transcoding Pipeline & HTTP Server (Port 8098)](#7-hls-transcoding-pipeline--http-server-port-8098)
8. [Scanner, Deduplication & Metadata Enrichment Engine](#8-scanner-deduplication--metadata-enrichment-engine)
9. [Video Quality Score (VQS), EBU R128 & Frame Sampling](#9-video-quality-score-vqs-ebu-r128--frame-sampling)
10. [Frontend Architecture & Zustand State Stores](#10-frontend-architecture--zustand-state-stores)
11. [Auto-Updater & Release Engineering (macOS & Windows)](#11-auto-updater--release-engineering-macos--windows)
12. [Security Model & Capabilities](#12-security-model--capabilities)
13. [Local Development, Testing & Troubleshooting](#13-local-development-testing--troubleshooting)

---

## 1. System Architecture & Runtime Topology

Szklana Skryznka runs as a single native desktop process hosting an embedded WebView (`main` + optional `tv-client` window), an asynchronous Tokio runtime, an embedded SQLite WAL database, a local HTTP/HLS server on `127.0.0.1:8098`, a recursive filesystem watcher, and a 2-phase background media analysis worker.

```
┌──────────────────────────────────────────────────────────────────────────────┐
│                         WEBVIEW LAYER (React 19 / Vite 7)                    │
│  ┌────────────────────────────────────┐  ┌────────────────────────────────┐  │
│  │ Window: "main"                     │  │ Window: "tv-client"            │  │
│  │ App → Sidebar + 8 Pages            │  │ /?view=tv&channel=<id>         │  │
│  │ UpdateBanner · Zustand Stores      │  │ Fullscreen Live TV Player      │  │
│  └─────────────────┬──────────────────┘  └───────────────┬────────────────┘  │
└────────────────────┼─────────────────────────────────────┼───────────────────┘
                     │        Tauri v2 IPC / Events        │
┌────────────────────▼─────────────────────────────────────▼───────────────────┐
│                      RUST CORE (Tauri 2 + Tokio Runtime)                     │
│                                                                              │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────────┐  │
│  │  commands.rs │  │  playout.rs  │  │ scheduler.rs │  │   scanner.rs     │  │
│  │  60+ IPC cmds│  │  Linear EPG  │  │ 5 Profiles + │  │  Walk + Dedup +  │  │
│  │  HLS Server  │  │  ms position │  │ Gap Filling  │  │  Online APIs     │  │
│  └──────┬───────┘  └──────┬───────┘  └──────┬───────┘  └────────┬─────────┘  │
│         │                 │                 │                   │            │
│  ┌──────▼─────────────────▼─────────────────▼───────────────────▼─────────┐  │
│  │  lib.rs: Tray Menu · FS Watcher (notify) · Background Quality Worker   │  │
│  │  media_engine.rs: FFprobe JSON · EBU R128 · Blur/Block · VQS           │  │
│  │  db.rs: SqlitePool (max 5, WAL, busy_timeout=5s, foreign_keys=ON)      │  │
│  └────────────────────────┬──────────────────────────────┬────────────────┘  │
└───────────────────────────┼──────────────────────────────┼───────────────────┘
                            │                              │
            ┌───────────────▼──────────┐    ┌──────────────▼──────────────┐
            │ SQLite (WAL)             │    │ FFmpeg / FFprobe Subprocess │
            │ szklana_skryznka.db      │    │ → <AppData>/hls_out/*.ts    │
            │ + <AppData>/posters/     │    │ → HTTP 127.0.0.1:8098       │
            └──────────────────────────┘    └─────────────────────────────┘
```

### Window Lifecycle
- **`main` window**: Intercepted on `WindowEvent::CloseRequested` in `src-tauri/src/lib.rs` — calls `api.prevent_close()` and `window.hide()` so the app stays resident in the macOS menu bar / Windows system tray.
- **`tv-client` window**: Closes and destroys normally on `CloseRequested` so audio playback and WebView JavaScript terminate immediately.
- **App Exit (`RunEvent::Exit` / `ExitRequested` / `quit_app`)**: Invokes `commands::cleanup_orphaned_ffmpeg()` and kills the active FFmpeg process group (`killpg`) so no background encoders survive shutdown.

---

## 2. Repository & Module Layout

```
Szklana Skryznka/                          # Repository root
├── README.md                              # GitHub front-page overview
├── LICENSE                                # MIT License
├── .github/workflows/
│   ├── release.yml                        # Signed macOS + Windows Tauri release & latest.json
│   └── pages.yml                          # Automatic GitHub Pages deployment for docs/
├── docs/
│   ├── index.html                         # GitHub Pages landing website
│   ├── styles.css                         # Landing page design system
│   ├── script.js                          # Release auto-detection & progressive interactions
│   ├── USER_GUIDE.md                      # Exhaustive operator & viewer manual
│   └── TECHNICAL_GUIDE.md                 # This document
└── Szklana Skryznka/                      # Tauri application workspace
    ├── package.json                       # Frontend dependencies & Vite/Tauri scripts
    ├── vite.config.ts                     # Vite 7 config (dev port 1420)
    ├── tsconfig.json                      # TypeScript 5.8 strict config
    ├── tailwind.config.js                 # Custom dark broadcast palette (accent/onair/panel)
    ├── src/
    │   ├── main.tsx                       # React 19 root mount
    │   ├── App.tsx                        # Routing, splash gate, TV client split, UpdateBanner
    │   ├── store.ts                       # 8 Zustand stores + shared TypeScript interfaces
    │   ├── hooks/
    │   │   └── useKeyboardShortcuts.ts    # Ref-stabilized global shortcut hooks
    │   ├── components/
    │   │   ├── Sidebar.tsx                # Collapsible nav + API LEDs + legacy settings modal
    │   │   ├── TemplatesPanel.tsx         # Schedule template CRUD & one-click apply
    │   │   └── UpdateBanner.tsx           # Tauri v2 auto-updater banner & progress UI
    │   └── pages/
    │       ├── OnAir.tsx                  # Live monitor, channel switcher, telemetry, lineup
    │       ├── TvClient.tsx               # Dedicated TV window (?view=tv&channel=<id>)
    │       ├── Grid.tsx                   # 7-day EPG drag-and-drop grid + Library drawer
    │       ├── Library.tsx                # Catalog browser, filters, bulk actions, inspector
    │       ├── Database.tsx               # AG Grid spreadsheet editor + CSV import/export
    │       ├── Health.tsx                 # Stats leaderboard, health gauges, history, heatmap
    │       ├── Suggestions.tsx            # 100k reference catalog + Genre Affinity engine
    │       ├── Watchlist.tsx              # Acquisition watchlist + Schedule insertion
    │       ├── Settings.tsx               # APIs, Broadcast presets, Library paths, Updates
    │       └── SplashScreen.tsx           # Boot sequence screen
    └── src-tauri/
        ├── Cargo.toml                     # Rust dependencies (Tauri 2, sqlx, updater, process)
        ├── tauri.conf.json                # App metadata, bundle config, updater endpoints
        ├── capabilities/default.json      # Permissions for ["main", "tv-client"]
        ├── migrations/                    # 11 timestamped SQLite migrations (WAL + indexes + sync_offset_ms)
        ├── assets/
        │   ├── hls.min.js                 # Locally bundled pinned hls.js (zero external CDN)
        │   └── player.html                # Offline-capable LAN Web Player UI
        ├── binaries/                      # Bundled FFmpeg sidecar binary
        └── src/
            ├── main.rs                    # Binary entrypoint → szklana_skryznka_lib::run()
            ├── lib.rs                     # Setup, tray, watchers, workers, command handler
            ├── db.rs                      # SQLite pool init (WAL, 64MB cache, 256MB mmap), migrations, seed
            ├── models.rs                  # Serde + sqlx::FromRow structs
            ├── commands.rs                # Core IPC handlers (library, schedules, settings, renamer, custom DB tester)
            ├── transcoder.rs              # Async Tokio FFmpeg HLS transcoder (HW H.264, -accurate_seek, setsid/killpg)
            ├── hls_server.rs              # Async Tokio TcpListener HTTP/HLS server (port 8098, tokio::io::copy, CSRF/Host guards)
            ├── subtitles.rs               # SRT→WebVTT shifting, singleflight MKV extraction, confidence-gated Auto-Sync
            ├── os_icons.rs                # Dynamic native tray, window & macOS Dock/Cmd+Tab theme icons
            ├── secrets.rs                 # Sensitive API credential storage helpers
            ├── playout.rs                 # Real-time PlayoutState computation
            ├── scheduler.rs               # ChannelProfile rules & atomic transactional gap-fill generator
            ├── scanner.rs                 # Single-pass walk, OnceLock regexes, per-type routing, candidate scorer, Custom REST, dedup
            └── media_engine.rs            # FFprobe JSON + bundled ffmpeg -i fallback, EBU R128, frame metrics, unified VQS
```

---

## 3. Rust Backend Deep Dive

### Startup Sequence (`lib.rs`)
1. **Orphan Cleanup**: `commands::cleanup_orphaned_ffmpeg()` terminates any leftover FFmpeg processes from prior crashes.
2. **Native Menus & System Tray**: Constructs the macOS Settings submenu (`TMDb API Key...`, `Purge Library & Database...`) and the persistent tray menu (`status`, `progress`, `watched_path`, API statuses, `pause_scans` checkbox, `Recent Analyses` submenu, `Open`, `Quit`).
3. **Database Init**: `db::init_db(&handle)` creates `<AppData>/szklana_skryznka.db`, enables WAL mode + `foreign_keys = ON` + `busy_timeout = 5s`, runs all SQL migrations, runs `add_column_if_missing` idempotently, and seeds `all_movies` (100,000 rows in batches of 100) if empty.
4. **Flag Reset**: Resets `scan_in_progress = 'false'` and `scan_stop_requested = 'false'` so interrupted scans never block background workers.
5. **Async Background Tasks**:
   - **Maintenance Pass**: Cleans stale `Movie` tags on `<1800s` shorts and backfills `media_files` missing `video_codec`.
   - **Startup Scan**: Iterates comma-separated `scanned_paths`, prunes missing files within each root, indexes new files, resets `scan_in_progress = 'false'`, and emits `library-updated`.
   - **Filesystem Watcher (`notify`)**: Polls `scanned_paths` every 5s, dynamically watches/unwatches directories recursively, ignores hidden dotfiles and `.db*` files, and triggers `scanner::scan_directory` on changes.
   - **2-Phase Quality Worker**: Polls every 2s (honoring `pause_background_scans` and `scan_in_progress`):
     - *Auto-enqueue*: Creates `analysis_jobs` for files with `quality_score_done = 0`.
     - *Stage 1*: Runs `scanner::extract_metadata` (FFprobe) on up to 5 files with `video_codec = 'Unknown'`, calculates initial score, and emits `library-updated`.
     - *Stage 2*: Picks the oldest `pending` job in `analysis_jobs`, runs `media_engine::run_ffmpeg_ebur128` + 10-keyframe `evaluate_visual_quality` (blur/block), computes real 1MB content checksum, updates `media_files` (`quality_score_done = 1`), runs second-layer deduplication, and emits `analysis-job-progress` + `library-updated`.
6. **Managed State & HTTP Server**: Registers `SqlitePool`, `TranscoderState`, and `RecentHistory` in Tauri state, then spawns `commands::start_hls_server(hls_dir)` on `127.0.0.1:8098`.

---

## 4. SQLite Database Schema & Migrations

Database path:
- **macOS**: `~/Library/Application Support/com.george.szklana-skryznka/szklana_skryznka.db`
- **Windows**: `%APPDATA%\com.george.szklana-skryznka\szklana_skryznka.db`

### Migrations (`src-tauri/migrations/`)
| Migration | Purpose |
|---|---|
| `20260621000000_init.sql` | Core 15 tables + performance indexes (`channels`, `actors`, `directors`, `media_items`, `media_files`, join tables, `genres`, `tags`, `subtitles`, `schedules`, `schedule_entries`, `schedule_templates`, `template_entries`, `playback_history`, `watchlists`, `settings`). |
| `20260621010000_analysis.sql` | Adds `video_bitrate`, `frame_rate`, `audio_channels`, `audio_language` to `media_files`. |
| `20260621020000_all_movies.sql` | Creates `all_movies` 100k reference table. |
| `20260621030000_quality_score.sql` | Adds `quality_score` to `media_files`. |
| `20260621040000_quality_score_done.sql` | Adds `quality_score_done` flag to `media_files`. |
| `20260621050000_analysis_jobs.sql` | Creates `analysis_jobs` queue table + status/file indexes. |
| `20260901000000_suggestion_watchlists.sql` | Creates `suggestion_watchlists` table (`all_movie_id UNIQUE`). |
| `20261225000000_perf_indexes.sql` | Adds composite schedule & media lookup indexes. |
| `20261227000000_audit_v4_indexes.sql` | Adds audit v4 query & dedup indexes. |
| `20261227010000_perf_v1_indexes.sql` | Adds performance v1 covering indexes (`media_files`, `schedule_entries`, `subtitles`, `media_tags`). |
| `20261227020000_subtitle_sync_offset.sql` | Adds `subtitles.sync_offset_ms` for persisted confidence-gated Auto-Sync & manual offsets. |

Runtime schema extensions in `db.rs` (`add_column_if_missing`):
- `media_files`: `audio_tracks`, `embedded_subtitles`, `color_space`, `color_transfer`, `color_primaries`, `video_profile`, `video_level`, `audio_sample_rate`, `ebur128_loudness`, `vmaf_score`.
- `media_items`: `rt_score`, `imdb_score`, `imdb_id`, `play_count` (`DEFAULT 0`).

### Core Entity Relationships
- `channels (1) → (N) schedules (1) → (N) schedule_entries (N) → (1) media_items`
- `media_items (1) → (N) media_files` (CASCADE)
- `media_items (1) → (N) subtitles` (CASCADE)
- `media_items (N) ↔ (N) genres / tags / actors / directors` via `media_*` join tables (CASCADE)
- `media_files (1) → (N) analysis_jobs` (CASCADE)
- `schedule_templates (1) → (N) template_entries` (CASCADE)
- `channels (1) → (N) playback_history (N) → (1) media_items` (CASCADE)

---

## 5. Complete Tauri IPC Command Reference (60+ Commands)

All commands are registered in `src-tauri/src/lib.rs` and implemented in `src-tauri/src/commands.rs`.

### Library & Metadata
| Command | Arguments | Returns | Description |
|---|---|---|---|
| `scan_library` | `path: String` | `String` | Adds path to `scanned_paths`, runs recursive scan + deduplication, resets `scan_in_progress`. |
| `stop_scan` | — | `()` | Sets `scan_stop_requested = 'true'`. |
| `get_media` | — | `Vec<MediaItemDetails>` | Returns all media items hydrated with files, subtitles, genres, tags, actors, directors. |
| `save_media` | `details: MediaItemDetails` | `String` | Upserts `media_items` (`ON CONFLICT DO UPDATE`), refreshes join tables, cleans tags, runs dedup. |
| `delete_media` | `id: String` | `String` | Deletes item from SQLite (cascades files/subs/joins; does not touch disk). |
| `refresh_item_metadata` | `item_id: String`, `search_override?: String` | `String` | Re-fetches online metadata from TMDb/OMDb/TVmaze/Jikan, caches poster locally, updates tags. |
| `select_directory` | — | `Option<String>` | Native OS folder picker (`rfd`). |
| `select_custom_poster` | — | `Option<String>` | Native image picker; copies image into `<AppData>/posters/`. |
| `get_watched_paths` | — | `Vec<String>` | Lists watched library directories from `settings.scanned_paths`. |
| `remove_watched_path` | `path: String` | `Vec<String>` | Removes a directory from `scanned_paths`. |

### Subtitles
| Command | Arguments | Returns | Description |
|---|---|---|---|
| `get_subtitles` | `media_item_id: String` | `Vec<Subtitle>` | Lists external subtitle rows from SQLite. |
| `get_media_subtitles` | `media_item_id: String`, `file_path?: String` | `Vec<SubtitleRecordInfo>` | Combines external DB subtitles + FFprobe-discovered embedded subtitle tracks. |
| `read_subtitle_content` | `file_path?: String`, `subtitle_id?: String`, `track_index?: usize` | `String` | Reads external `.srt`/`.vtt` or extracts embedded track to SRT via FFmpeg (`-map 0:s:<idx>`). |
| `import_subtitle` | `media_item_id`, `language`, `subtitle_type`, `file_path` | `String` | Inserts external subtitle association. |
| `select_subtitle_file` | — | `Option<String>` | Native file picker filtered to `.srt`, `.vtt`, `.ass`, `.ssa`. |
| `search_opensubtitles` | `item_id: String` | `Vec<OpenSubtitlesResult>` | Queries OpenSubtitles v1 API (or returns structured mocks when unconfigured). |
| `auto_sync_subtitle` | `subtitle_id`, `file_path`, `force_recompute?` | `AutoSyncResult` | Confidence-gated 2-tier Auto-Sync (embedded = `0ms`, cached DB, Tier 1 ref track `z >= 4.5`, Tier 2 FFmpeg `silencedetect` VAD `z >= 4.0`). |
| `save_subtitle_offset` | `subtitle_id`, `offset_ms` | `()` | Persists manual subtitle sync offset to `subtitles.sync_offset_ms`. |
| `preview_auto_rename_media` / `apply_auto_rename_media` | `template: String` | Preview list / summary | Dry-run preview and safe same-directory media + co-located `.srt`/`.vtt` renaming. |
| `test_custom_rest_provider` | `provider`, `sample_query` | Preview JSON | SSRF-guarded HTTPS-only tester for user-defined Custom REST/JSON metadata databases. |
| `cache_all_remote_artwork` | — | Summary JSON | Downloads all remote posters/backdrops into `<AppData>/posters/` for Offline Mode. |
| `download_opensubtitles` | `media_item_id`, `file_id`, `language` | `String` | Downloads SRT next to video file and inserts DB record. |

### Channels, Scheduling & Templates
| Command | Arguments | Returns | Description |
|---|---|---|---|
| `get_channel_status` | — | `Vec<Channel>` | Lists channels (seeds `chan_default` if empty). |
| `create_channel` | `name: String`, `profile_name: String` | `Channel` | Creates a new channel with a `ChannelProfile`. |
| `delete_channel` | `channel_id: String` | `()` | Deletes channel (`chan_default` is protected). |
| `get_schedule_entries` | `channel_id`, `start_time_iso`, `end_time_iso` | `Vec<ScheduleEntryDetails>` | Fetches entries overlapping `[start, end]`, hydrated with media metadata. |
| `create_schedule` | `channel_id`, `media_item_id`, `start_time_iso`, `is_locked`, `explanation` | `String` | Schedules a single item (auto-creates parent `schedules` row if needed). |
| `update_schedule` | `entry_id`, `start_time_iso`, `end_time_iso`, `is_locked` | `String` | Updates entry timing and lock flag. |
| `delete_schedule_entry` | `entry_id: String` | `String` | Deletes a schedule entry. |
| `start_channel` | `channel_id`, `profile_name`, `start_time_iso`, `end_time_iso`, `policy` | `usize` | Runs `scheduler::generate_auto_schedule` to fill all gaps in `[start, end]`. |
| `get_schedule_templates` | — | `Vec<Value>` | Lists all templates with their ordered `template_entries`. |
| `create_schedule_template` | `name`, `description?`, `entries: Vec<TemplateEntryInput>` | `String` | Creates a template and its time-block entries. |
| `delete_schedule_template` | `template_id: String` | `()` | Deletes template (cascades entries). |
| `apply_template` | `channel_id`, `template_id`, `start_time_iso` | `String` | Applies template blocks to unoccupied slots using least-played matching items. |

### Playout, Transcoding & Windows
| Command | Arguments | Returns | Description |
|---|---|---|---|
| `get_current_program` | `channel_id`, `current_time_iso` | `PlayoutState` | Computes `active_entry`, `next_entry`, `previous_entry`, and `playout_position_ms`. |
| `get_next_program` | `channel_id`, `current_time_iso` | `Option<ScheduleEntryDetails>` | Convenience wrapper returning `PlayoutState.next_entry`. |
| `start_transcode` | `file_path`, `start_time_sec`, `audio_track_index?`, `channel_id?`, `force_restart?` | `String` | Launches FFmpeg HLS transcoder in its own POSIX session (`setsid`), honors `hls_quality`, updates `NOW_PLAYING`, waits until `.m3u8` + first `.ts` (>64KB) exist. |
| `stop_transcode` | — | `()` | Sends `SIGKILL` to FFmpeg process group (`killpg`), cleans `<AppData>/hls_out`. |
| `get_hls_status` | — | `HlsStatus` | Returns `{ is_streaming, current_file, hls_url, playout_start_sec }`. |
| `get_player_url` | — | `String` | Returns `"http://127.0.0.1:8098/player"`. |
| `open_tv_window` | `channel_id?: String` | `()` | Opens/focuses `tv-client` window at `/?view=tv&channel=<id>` and emits `tv-channel-changed`. |
| `open_app_window` | — | `()` | Shows and focuses `main` window. |
| `quit_app` | — | `()` | Kills transcoder and exits app cleanly. |

### Analytics, Media Probing, Suggestions, Watchlist & Settings
| Command | Arguments | Returns | Description |
|---|---|---|---|
| `record_movie_played` | `media_item_id`, `channel_id?`, `duration_aired?` | `()` | Increments `play_count` & inserts `playback_history` (deduplicated within 5 minutes). |
| `get_playback_history` | `limit?: i64` | `Vec<Value>` | Returns recent confirmed airings joined with channel & media info. |
| `get_genre_heatmap` | — | `Vec<Value>` | Aggregates `playback_history` × `genres` by day of week (top 15 genres). |
| `run_diagnostics` | — | `DiagnosticsReport` | Counts missing posters/backdrops/synopses/en+fr subs and lists duplicate checksums/titles. |
| `get_video_quality_score` | `file_path: String` | `VideoQualityScore` | Computes 7-dimension VQS with deductions and upgrade recommendations. |
| `open_media` / `read_media_metadata` / `list_media_streams` | `path: String` | Stream/Meta structs | FFprobe universal stream and container inspection. |
| `extract_media_thumbnail` | `path: String`, `timestamp: f64` | `String` | Extracts single JPEG frame to temp dir. |
| `get_analysis_queue` / `enqueue_media_analysis` / `retry_failed_jobs` / `clear_completed_jobs` | job/file IDs | Queue state | Manages background `analysis_jobs` table. |
| `get_smart_suggestions` | `min_rating?: f64` | `Vec<Value>` | Queries `all_movies` weighted by top 3 played genres from `media_genres`. |
| `add_to_suggestion_watchlist` / `get_suggestion_watchlist` / `remove_from_suggestion_watchlist` | movie fields / `id` | Watchlist | CRUD for `suggestion_watchlists`. |
| `add_watchlist_item_to_schedule` | `channel_id`, `title`, `preferred_date_iso?` | `String` | Schedules an acquired watchlist item in the next open slot. |
| `get_setting` / `set_setting` / `get_all_settings` | `key`, `value` | Settings | Key-value persistence in `settings` table. |
| `purge_database` | `target: "library" \| "schedule" \| "all_keep_settings" \| "all"` | `String` | Purges targeted tables and emits `library-updated` + `database-purged`. |

---

## 6. Tauri Event Bus Reference

| Event Name | Direction | Payload | Purpose |
|---|---|---|---|
| `library-updated` | Backend → Frontend | `()` | Triggers silent `useLibraryStore.fetchItems(true)` refresh. |
| `scan-progress` | Backend → Frontend / Tray | `i32` (`0..=100`) | Updates Library scan bar and tray progress bar. |
| `analysis-job-progress` | Backend → Frontend | `{ job_id, media_file_id, filename, progress, stage }` | Updates live per-item analysis progress in `useAnalysisStore`. |
| `tv-channel-changed` | Backend → `tv-client` | `String` (`channel_id`) | Switches active channel inside an already-open TV window. |
| `select-media-item` | Tray → `main` | `String` (`media_item_id`) | Opens a recently analyzed item from the tray menu. |
| `menu-set-api-key` / `menu-purge-database` | Native Menu → `main` | `()` | Opens configuration modal from macOS menu bar. |
| `database-purged` | Backend → Frontend | `String` (`target`) | Notifies UI after a purge completes. |

---

## 7. HLS Transcoding Pipeline & HTTP Server (Port 8098)

`commands::start_hls_server` binds a hardened multithreaded TCP HTTP/1.1 server on `0.0.0.0:8098` (with `Host` header DNS-rebinding validation, looped `\r\n\r\n` header reads, `X-Content-Type-Options: nosniff`, and strict CORS allowlist).

### Endpoints
| Endpoint | Method | Description |
|---|---|---|
| `/player` | `GET` | 100% offline-capable HTML5 live player using locally bundled `/assets/hls.min.js` (with Safari native fallback), strict `Content-Security-Policy`, DOM-safe menus (`createElement`), 5s auto-hide overlay, 2-minute intro card, and EN/FR localization. |
| `/assets/hls.min.js` | `GET` | Locally bundled pinned `hls.js@1.5.20` served via `include_bytes!` (zero external CDN dependency). |
| `/api/favicon`, `/favicon.ico` | `GET` | Serves the active celebration's full-theme PNG icon or the default Szklana Skryznka logo. |
| `/api/now-playing` | `GET` | Returns JSON `NowPlayingInfo` (`title`, `media_type`, `year`, `director`, `synopsis`, `poster_url`, `duration`, `position`, `next_title`, `next_year`, `started_at`, `audio_tracks`, `active_audio_track`, `subtitles`, `sub_style`, `app_lang`). |
| `/api/poster?path=...` | `GET` | Serves local poster images strictly canonicalized inside `app_data_dir/posters` (`.jpg`/`.jpeg`/`.png`/`.webp`). |
| `/api/subtitle?id=...` | `GET` | Serves time-shifted WebVTT for external or embedded MKV subtitle tracks (`Weak`-ref singleflight lock + private `app_data_dir/sub_cache` capped at 200 files / 50 MB, 50s write timeout). |
| `/api/switch-audio?track=N` | `POST` | Restarts live HLS transcode on selected audio track. Protected against CSRF: requires `POST`, trusted `Origin`, `X-Szklana-Action: switch-audio` header, and `track_idx` bounds check. |
| `/hls/stream.m3u8` | `GET` / `HEAD` | Rewrites segment paths and serves atomic `temp_file` HLS playlist; returns `503` with `Retry-After: 1` while warming up. |
| `/hls/stream-XXXXX.ts` | `GET` / `HEAD` | Serves MPEG-TS segments (`video/mp2t`, canonicalized strictly inside `hls_out`). |
| `/media_file?path=...` | `GET` | HTTP Byte-Range (`206 Partial Content`) local media proxy strictly restricted to canonical regular files registered in SQLite `media_files` (`.ts`/symlinks/unregistered paths blocked). |

### FFmpeg Quality Presets (`settings.hls_quality`)
All presets pass `-protocol_whitelist file`, `-loglevel warning -nostats`, `-pix_fmt yuv420p -profile:v high -preset superfast` (ensuring 10-bit anime MKVs decode smoothly in browsers), and `-readrate 1 -readrate_initial_burst 12 -readrate_catchup 1.5`.

| Preset | Video Codec | Bitrate | Scale |
|---|---|---|---|
| `low` | `libx264` (`superfast`) | `1500k` | `scale=-2:720` |
| `standard` (default) | `libx264` (`superfast`) | `3200k` (`4500k` if 4K) | `scale=-2:1080` if 4K |
| `high` | `libx264` (`superfast`) | `6000k` | `scale=-2:1080` if 4K |
| `passthrough` | `copy` | Original | Original |

Audio is normalized to AAC Stereo `128k` / `44.1 kHz` with 4-second `independent_segments` (`-hls_list_size 20`, `-hls_delete_threshold 12`). Process-group lifecycle uses checked `setsid()` + verified `killpg()` under canonical lock ordering (`process` → `current_file`) and 8 KiB tail-bounded error logs.

---

## 8. Scanner, Deduplication & Metadata Enrichment Engine

### Scan Pipeline (`scanner::scan_directory`)
1. **Scoped Pruning**: Removes `media_files` and external `subtitles` whose `path.starts_with(root)` and `!path.exists()` (protecting unmounted external drives outside `root`).
2. **File Discovery**: Recursively walks `root` for videos (`mp4`, `mkv`, `avi`, `mov`, `webm`) and subtitles (`srt`, `ass`, `vtt`).
3. **Filename Parsing**: Infers `media_type` (`Episode` via `\b(s\d{1,2}e\d{1,2}|\d{1,2}x\d{2})\b`, station asset keywords, or `Movie`), extracts `year` and cleaned `title`.
4. **Metadata Resolution Waterfall**:
   - **TMDb** (v3 `api_key` or v4 `Bearer` token if `len > 45`) → **OMDb** (adds IMDb rating, Rotten Tomatoes %, `imdb_id`)
   - **TVmaze** (free, no key) for `TVShow` / `Episode`
   - **Jikan** (free, no key) for `Anime`
   - **Local `all_movies` fallback** → generic fallback
5. **Local Poster Cache**: Downloads remote posters to `<AppData>/posters/<uuid>.<ext>`.
6. **Multi-Layer Deduplication** (`run_second_layer_deduplication`):
   - Merges duplicate items sharing `poster_path`, `synopsis` (>50 chars), `imdb_id`, exact/high-overlap titles with matching years, or identical 1MB content checksums.
   - Reassigns `media_files`, `subtitles`, `schedule_entries`, and `playback_history` to the highest-quality surviving `media_item_id` before deleting duplicates.

---

## 9. Video Quality Score (VQS), EBU R128 & Frame Sampling

Szklana Skryznka uses a **single unified Reference-Benchmarked scoring engine** in `src-tauri/src/media_engine.rs` (`compute_quality_score_unified`) shared by Pass 1, Pass 2, Library badges, Database Viewer, and the Inspector modal (`get_video_quality_score`).

### Reference Benchmark (`100.0`)
- **Video**: `4K (2160p)` · `10-bit+ HDR` (BT.2020 + PQ/HLG) · `AV1` / `HEVC Main 10` · codec-normalized transparency bitrate (`≥ 24 Mbps` 4K HEVC/AV1 or `≥ 40 Mbps` 4K H.264) · `≥ 23.976 fps`.
- **Audio**: Lossless (`TrueHD/Atmos`, `DTS-HD MA`, `FLAC`, `PCM`) · `7.1` channels · `≥ 96 kHz` · broadcast-safe loudness (`-26` to `-14 LUFS`).

### 7-Dimension Weights
- **Visual Quality (30%)**: Resolution (`0–45`) + Codec-normalized bitrate transparency (`0–35`) + Color/HDR (`0–15`) + FPS (`0–5`); blended `75% technical + 25% sampled visual` when Pass 2 blur/block metrics exist.
- **Audio Quality (25%)**: Codec tier (`0–45`) + Channels (`0–30`) + Sample rate (`0–15`) + EBU R128 / bitrate health (`0–10`).
- **Encoding Quality (15%)**: Codec generation + bit-depth profile + bitrate-starvation penalty.
- **Container Quality (10%)**: Modern container (`.mkv`/`.mp4`/`.m4v`) + embedded subtitle/multi-audio bonuses.
- **Compatibility (10%)**: Direct WebKit playout vs HLS transcode requirement.
- **Integrity (5%)**: Non-zero duration, valid video dimensions, valid audio stream.
- **Archival Quality (5%)**: Lossless audio, 10-bit/HDR, archival container, multi-track/subtitles.

### Low-Resource Pass 2 Execution (`lib.rs` & `media_engine.rs`)
- **Auto-Yield**: Background Pass 2 checks `TranscoderState` and pauses automatically whenever live HLS transcoding is active.
- **OS Low Priority**: Pass 2 FFmpeg subprocesses run with `-threads 1` and `setpriority(PRIO_PROCESS, 0, 15)` on Unix / `BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW` on Windows.
- **Audio-Only Loudness**: `run_ffmpeg_ebur128` passes `-vn -sn` and analyzes 6 seconds starting at 30% of duration (~90% less CPU than decoding video).
- **Strategic Keyframe Sampling**: `evaluate_visual_quality` samples 5 frames (`15%, 35%, 50%, 70%, 85%`) with a `400 ms` breather between frames and a `2 s` cooldown between files.

---

## 10. Frontend Architecture & Zustand State Stores

State is modularized into 8 Zustand stores in `src/store.ts`:
- `useLibraryStore`: `items`, `isScanning`, `scanProgress`, `searchQuery`, `fetchItems`, `scanLibrary`, `saveMetadata`, `deleteItem`.
- `useScheduleStore`: `entries`, `selectedProfile`, `selectedPolicy`, `fetchEntries`, `generateSchedule`, `addEntry`, `updateEntry`.
- `useChannelStore`: `channels`, `activeChannelId`, `playoutState`, `fetchChannels`, `fetchPlayoutState`, `createChannel`, `deleteChannel`.
- `usePlayerStore`: `isPlaying`, `playoutPosition`, `isFullscreen`, `volume`.
- `useDiagnosticsStore`: `report`, `fetchReport`.
- `useNotificationStore`: Toast queue (`info` / `success` / `error`) with 4s auto-dismiss.
- `useAnalysisStore`: `jobs`, live `activeProgress` map keyed by `mediaFileId`.
- `useWatchlistStore`: `items`, `fetchWatchlist`, `addItem`, `removeItem`, `isInWatchlist`.

---

## 11. Auto-Updater & Release Engineering (macOS & Windows)

Szklana Skryznka uses **Tauri v2's official signed updater** (`tauri-plugin-updater` + `tauri-plugin-process`) backed by **GitHub Releases**.

### How It Works
1. `src-tauri/tauri.conf.json` sets `"bundle": { "createUpdaterArtifacts": true }` and configures `plugins.updater.endpoints` to:
   ```
   https://github.com/kjam268/Szklana-Skryznka/releases/latest/download/latest.json
   ```
2. On startup (after a 3-second delay) and on demand in **Settings → About**, `src/components/UpdateBanner.tsx` calls `check()` from `@tauri-apps/plugin-updater`.
3. If `latest.json` advertises a version newer than `Cargo.toml` / `tauri.conf.json` for the current OS/arch (`darwin-aarch64`, `darwin-x86_64`, `windows-x86_64`), the user sees an update banner with release notes.
4. Clicking **UPDATE & RELAUNCH** calls `update.downloadAndInstall(onProgress)`, verifies the Minisign cryptographic signature against `pubkey`, installs the bundle, and invokes `relaunch()` from `@tauri-apps/plugin-process`.

### One-Time Signing Key Setup (Maintainers)

Generate a Tauri signing keypair locally:
```bash
cd "Szklana Skryznka"
npx tauri signer generate -w ~/.tauri/szklana-skryznka.key
```

1. Copy the generated **public key** (`~/.tauri/szklana-skryznka.key.pub`) into `src-tauri/tauri.conf.json` → `plugins.updater.pubkey`.
2. Add two GitHub Repository Secrets in **Settings → Secrets and variables → Actions**:
   - `TAURI_SIGNING_PRIVATE_KEY`: full contents of `~/.tauri/szklana-skryznka.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the password you chose (leave blank if none)

### Publishing a New Release

1. Sync all manifests (`package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`) and `Cargo.lock` with one command:
   ```bash
   cd "Szklana Skryznka"
   npm run sync-version -- 0.9.6
   cd src-tauri && cargo update --workspace --offline
   ```
2. Commit, push `main`, and push the matching tag:
   ```bash
   git add -A && git commit -m "chore: release v0.9.6"
   git push origin main && git tag v0.9.6 && git push origin v0.9.6
   ```
3. [`.github/workflows/release.yml`](../.github/workflows/release.yml) runs `scripts/sync-version.mjs`, verifies SHA-256 checksums for all macOS & Windows FFmpeg static binaries (`b6.1.1`), builds macOS Apple Silicon (`aarch64-apple-darwin`) and Intel (`x86_64-apple-darwin`, cross-compiled on `macos-latest`) plus Windows x64 (`x86_64-pc-windows-msvc`), signs the Tauri Auto-Updater archives, and publishes installers + `latest.json` to GitHub Releases.

---

## 12. Security Model & Capabilities

- **Window-Isolated Tauri Capabilities:**
  - `src-tauri/capabilities/default.json` grants `main` (`core:default`, `opener:default`, `updater:default`, `process:default`).
  - `src-tauri/capabilities/tv-client.json` restricts `tv-client` to minimal playback permissions (`core:event:allow-listen`, `core:event:allow-unlisten`, fullscreen/close/focus — **no** `emit`, `updater`, `opener`, or `process`).
  - Privileged IPC commands (`purge_database`, `scan_library`, `stop_scan`, `delete_media`, `import_subtitle`, `remove_watched_path`, `get_setting` secrets, `set_setting`, `set_app_theme_icon`, `quit_app`) enforce `require_main_window(&window)` as defense-in-depth.
- **Tightened CSP & `assetProtocol.scope` (`tauri.conf.json`):** `object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'`; static asset scope limited to `$APPDATA/posters/**/*`, `$APPDATA/backdrops/**/*`, `$HOME/Movies/**/*`, `$HOME/Videos/**/*` (never `$APPDATA/**/*`).
- **Filesystem & Subprocess Hardening:**
  - `szklana_skryznka.db` (`-wal`/`-shm`) created with `0600` and `app_data_dir` with `0700` on Unix.
  - All FFmpeg/FFprobe invocations enforce canonical local files, `-protocol_whitelist file`, and finite non-negative timestamps.
  - `import_subtitle` & `read_subtitle_file_tolerant` enforce canonical regular files, subtitle extension allowlist, and a hard 5 MB read cap.
  - `walk_dir` skips symlinks and caps recursion depth at 64.
- **SQL Injection & Transaction Safety:** All queries use `sqlx` bound parameters; destructive/multi-step mutations (`purge_database`, `merge_duplicate_item_ids`, `record_movie_played`) execute atomically in SQLite transactions; fresh-install migrations are verified by automated tests (`db::db_tests::fresh_install_migrations_succeed_without_imdb_id_crash`).
- **Local HTTP Server Hardening (`:8098`):** `Host` header DNS-rebinding check, `POST` + `Origin` + `X-Szklana-Action` CSRF guard on `/api/switch-audio`, locally bundled `hls.min.js`, strict CSP, `X-Content-Type-Options: nosniff`, and DB-registered file containment on `/media_file`.
- **Cryptographic Updates:** Updater artifacts are verified with Minisign before installation; CI enforces `cargo test --lib` (24 tests), `cargo clippy --all-targets -- -D warnings`, `cargo audit`, and `npm audit --audit-level=high`.

---

## 13. Local Development, Testing & Troubleshooting

```bash
cd "Szklana Skryznka"

# Frontend typecheck, audit & production bundle
npm audit --audit-level=high && npx tsc --noEmit && npm run build

# Rust tests, strict Clippy (including documented unsafe) & security audit
cd src-tauri
cargo test --lib
cargo clippy --all-targets -- -D warnings -D clippy::undocumented_unsafe_blocks
cargo audit

# Launch full desktop app in dev mode
cd .. && npm run tauri dev
```

### Common Dev Pitfalls
- **Port 1420 in use**: Vite dev server defaults to `1420` (configured in `tauri.conf.json`).
- **Port 8098 in use**: Another running instance of Szklana Skryznka owns the HLS server. Quit the tray icon before starting a second dev instance.
- **Missing FFmpeg sidecar**: `tauri.conf.json` declares `"externalBin": ["binaries/ffmpeg"]`. Ensure `src-tauri/binaries/ffmpeg-<target-triple>` exists before running `npm run tauri build`.
