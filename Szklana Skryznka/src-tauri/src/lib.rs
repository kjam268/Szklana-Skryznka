pub mod db;
pub mod models;
pub mod playout;
pub mod scanner;
pub mod scheduler;
pub mod commands;
pub mod media_engine;
pub mod secrets;
pub mod os_icons;
pub mod subtitles;
pub mod transcoder;
pub mod hls_server;
pub mod logging;

use tauri::Manager;
use tauri::Emitter;
use tauri::Listener;
use tauri::menu::{Menu, MenuItem, Submenu, CheckMenuItem};

pub struct RecentHistory {
    pub items: std::sync::Mutex<Vec<(String, String)>>,
}

/// Cross-platform clipboard writer (zero extra crate dependencies) used by the tray's "Copy LAN Stream URL".
fn copy_text_to_os_clipboard(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};

    #[cfg(target_os = "macos")]
    let candidates: &[(&str, &[&str])] = &[("pbcopy", &[])];
    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] = &[("clip", &[])];
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];

    for (bin, args) in candidates {
        if let Ok(mut child) = Command::new(bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                if stdin.write_all(text.as_bytes()).is_ok() {
                    drop(stdin);
                    if child.wait().map(|s| s.success()).unwrap_or(false) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let handle = app.handle().clone();

            // Initialize rotating file + stderr logging + panic hook (<AppData>/logs/szklana.log)
            let app_data_opt = handle.path().app_data_dir().ok();
            let log_dir = app_data_opt
                .as_ref()
                .map(|d| d.join("logs"))
                .unwrap_or_else(|| std::env::temp_dir().join("szklana_logs"));
            logging::init_logging(log_dir);

            // Terminate any orphaned ffmpeg processes left from previous runs/crashes
            commands::cleanup_orphaned_ffmpeg(app_data_opt.as_deref());
            
            // Build native macOS menus and append Settings submenu
            if let Ok(menu) = Menu::default(&handle) {
                if let Ok(settings_submenu) = Submenu::with_id(&handle, "settings_menu", "Settings", true) {
                    let api_key_item = MenuItem::with_id(&handle, "tmdb_api_key", "TMDb API Key...", true, None::<&str>).unwrap();
                    let purge_item = MenuItem::with_id(&handle, "purge_database", "Purge Library & Database...", true, None::<&str>).unwrap();
                    let _ = settings_submenu.append(&api_key_item);
                    let _ = settings_submenu.append(&purge_item);
                    let _ = menu.append(&settings_submenu);
                    let _ = app.set_menu(menu);
                }
            }

            // Create tray icon in macOS Finder menu bar
            let icon_bytes = include_bytes!("../icons/Szklana_Skryznka.png");
            let tray_image = tauri::image::Image::from_bytes(icon_bytes).expect("Failed to load tray icon");

            // Ensure macOS Dock & Cmd+Tab icon always starts with the original logo (even in dev mode)
            #[cfg(target_os = "macos")]
            {
                let _ = handle.run_on_main_thread(move || {
                    use objc2::AnyThread;
                    use objc2_app_kit::{NSApplication, NSImage};
                    use objc2_foundation::{MainThreadMarker, NSData};

                    if let Some(mtm) = MainThreadMarker::new() {
                        let ns_app = NSApplication::sharedApplication(mtm);
                        let ns_data = NSData::with_bytes(icon_bytes);
                        if let Some(ns_img) = NSImage::initWithData(NSImage::alloc(), &ns_data) {
                            // SAFETY: Verified on AppKit main thread via `MainThreadMarker`; `ns_img` is a valid retained `NSImage`.
                            unsafe {
                                ns_app.setApplicationIconImage(Some(&ns_img));
                            }
                        }
                    }
                });
            }

            // --- Compact Broadcast Header ---
            let on_air_item = MenuItem::with_id(&handle, "on_air_status", "Standby", false, None::<&str>).unwrap();
            let up_next_item = MenuItem::with_id(&handle, "up_next_status", "Next: None", false, None::<&str>).unwrap();

            // --- Broadcast Submenu ---
            let broadcast_submenu = Submenu::with_id(&handle, "broadcast_menu", "Broadcast", true).unwrap();
            let _ = broadcast_submenu.append(&MenuItem::with_id(&handle, "open_web_player", "Open Web Player", true, None::<&str>).unwrap());
            let _ = broadcast_submenu.append(&MenuItem::with_id(&handle, "copy_lan_url", "Copy LAN Stream URL", true, None::<&str>).unwrap());
            let _ = broadcast_submenu.append(&MenuItem::with_id(&handle, "open_tv_window", "Open TV Window", true, None::<&str>).unwrap());
            let _ = broadcast_submenu.append(&MenuItem::with_id(&handle, "stop_transcode", "Stop Live Transcode", true, None::<&str>).unwrap());

            // --- Compact Worker Status ---
            let status_item = MenuItem::with_id(&handle, "status", "Idle", false, None::<&str>).unwrap();
            let progress_item = MenuItem::with_id(&handle, "progress", "", false, None::<&str>).unwrap();
            let watched_path_item = MenuItem::with_id(&handle, "watched_path", "Watched: None", false, None::<&str>).unwrap();

            // --- Metadata Providers Submenu ---
            let providers_submenu = Submenu::with_id(&handle, "providers_menu", "Providers", true).unwrap();
            let tmdb_status_item = MenuItem::with_id(&handle, "tmdb_status", "TMDb: Checking...", false, None::<&str>).unwrap();
            let tvdb_status_item = MenuItem::with_id(&handle, "tvdb_status", "TheTVDB: Checking...", false, None::<&str>).unwrap();
            let anilist_status_item = MenuItem::with_id(&handle, "anilist_status", "AniList: Checking...", false, None::<&str>).unwrap();
            let omdb_status_item = MenuItem::with_id(&handle, "omdb_status", "OMDb: Checking...", false, None::<&str>).unwrap();
            let _ = providers_submenu.append(&tmdb_status_item);
            let _ = providers_submenu.append(&tvdb_status_item);
            let _ = providers_submenu.append(&anilist_status_item);
            let _ = providers_submenu.append(&omdb_status_item);

            // --- Recent Analyses Submenu ---
            let history_submenu = Submenu::with_id(&handle, "history", "Recent Analyses", true).unwrap();
            let recent_1 = MenuItem::with_id(&handle, "recent_1", "None", true, None::<&str>).unwrap();
            let recent_2 = MenuItem::with_id(&handle, "recent_2", "None", true, None::<&str>).unwrap();
            let recent_3 = MenuItem::with_id(&handle, "recent_3", "None", true, None::<&str>).unwrap();
            let _ = history_submenu.append(&recent_1);
            let _ = history_submenu.append(&recent_2);
            let _ = history_submenu.append(&recent_3);

            // --- Library & Tools Submenu (keeps top-level tray compact) ---
            let pause_scans_item = CheckMenuItem::with_id(&handle, "pause_scans", "Pause Background Scans", true, false, None::<&str>).unwrap();
            let offline_mode_item = CheckMenuItem::with_id(&handle, "offline_mode", "Offline Mode", true, false, None::<&str>).unwrap();
            let library_submenu = Submenu::with_id(&handle, "library_tools_menu", "Library", true).unwrap();
            let _ = library_submenu.append(&watched_path_item);
            let _ = library_submenu.append(&MenuItem::with_id(&handle, "scan_now", "Scan Now", true, None::<&str>).unwrap());
            let _ = library_submenu.append(&pause_scans_item);
            let _ = library_submenu.append(&offline_mode_item);
            let _ = library_submenu.append(&providers_submenu);
            let _ = library_submenu.append(&history_submenu);

            // --- Quick Navigation Submenu ---
            let nav_submenu = Submenu::with_id(&handle, "go_to_menu", "Go To", true).unwrap();
            let _ = nav_submenu.append(&MenuItem::with_id(&handle, "nav_onair", "On Air", true, None::<&str>).unwrap());
            let _ = nav_submenu.append(&MenuItem::with_id(&handle, "nav_grid", "The Grid", true, None::<&str>).unwrap());
            let _ = nav_submenu.append(&MenuItem::with_id(&handle, "nav_library", "Library", true, None::<&str>).unwrap());
            let _ = nav_submenu.append(&MenuItem::with_id(&handle, "nav_health", "Health", true, None::<&str>).unwrap());
            let _ = nav_submenu.append(&MenuItem::with_id(&handle, "nav_settings", "Settings", true, None::<&str>).unwrap());

            let tray_menu = Menu::with_items(&handle, &[
                &on_air_item,
                &up_next_item,
                &tauri::menu::PredefinedMenuItem::separator(&handle).unwrap(),
                &broadcast_submenu,
                &library_submenu,
                &nav_submenu,
                &tauri::menu::PredefinedMenuItem::separator(&handle).unwrap(),
                &status_item,
                &progress_item,
                &tauri::menu::PredefinedMenuItem::separator(&handle).unwrap(),
                &MenuItem::with_id(&handle, "open", "Open", true, None::<&str>).unwrap(),
                &MenuItem::with_id(&handle, "quit", "Quit", true, None::<&str>).unwrap(),
            ]).unwrap();

            let _tray = tauri::tray::TrayIconBuilder::with_id("main-tray")
                .icon(tray_image)
                .menu(&tray_menu)
                .show_menu_on_left_click(cfg!(target_os = "macos"))
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click {
                        button: tauri::tray::MouseButton::Left,
                        button_state: tauri::tray::MouseButtonState::Up,
                        ..
                    } = event {
                        if !cfg!(target_os = "macos") {
                            let app = tray.app_handle();
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    }
                })
                .build(app)?;

            // Listen to scan-progress event to display initial importation stats inside the status tray
            let status_item_progress = status_item.clone();
            let progress_item_progress = progress_item.clone();
            let handle_progress = handle.clone();
            let _ = handle.listen("scan-progress", move |event| {
                if let Ok(pct) = serde_json::from_str::<i32>(event.payload()) {
                    let _ = status_item_progress.set_text(format!("Importing: {}%", pct));
                    let filled = pct / 10;
                    let mut bar = String::new();
                    for i in 0..10 {
                        if i < filled {
                            bar.push('▰');
                        } else {
                            bar.push('▱');
                        }
                    }
                    let _ = progress_item_progress.set_text(format!("[{}] {}%", bar, pct));
                    if let Some(tray) = handle_progress.tray_by_id("main-tray") {
                        let _ = tray.set_tooltip(Some(format!("Importing: {}%", pct)));
                    }
                }
            });

            // Listen to av1-progress event to display real-time video encoding progress inside the menu bar icon menu
            let status_item_av1 = status_item.clone();
            let progress_item_av1 = progress_item.clone();
            let handle_av1 = handle.clone();
            let _ = handle.listen("av1-progress", move |event| {
                #[derive(serde::Deserialize)]
                #[allow(dead_code)]
                struct Av1ProgressPayload {
                    file_path: String,
                    status: String,
                    progress: u32,
                    eta_str: String,
                }
                if let Ok(payload) = serde_json::from_str::<Av1ProgressPayload>(event.payload()) {
                    let filename = std::path::Path::new(&payload.file_path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Media".to_string());
                    let display_title = if filename.chars().count() > 18 {
                        let truncated: String = filename.chars().take(16).collect();
                        format!("{}...", truncated)
                    } else {
                        filename.clone()
                    };
                    let _ = status_item_av1.set_text(format!("Encoding: {} (ETA: {})", display_title, payload.eta_str));
                    let filled = payload.progress / 10;
                    let mut bar = String::new();
                    for i in 0..10 {
                        if i < filled as usize {
                            bar.push('█');
                        } else {
                            bar.push('░');
                        }
                    }
                    let _ = progress_item_av1.set_text(format!("[{}] {}% (ETA: {})", bar, payload.progress, payload.eta_str));
                    if let Some(tray) = handle_av1.tray_by_id("main-tray") {
                        let _ = tray.set_tooltip(Some(format!("Encoding: {} ({}%) • ETA: {}", display_title, payload.progress, payload.eta_str)));
                    }
                }
            });

            tauri::async_runtime::block_on(async move {
                let pool = db::init_db(&handle).await.expect("Failed to initialize database");
                
                // Reset any stale flags & interrupted analysis jobs left from a previous crash/interruption
                let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'false')")
                    .execute(&pool)
                    .await;
                let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_stop_requested', 'false')")
                    .execute(&pool)
                    .await;
                let _ = sqlx::query("UPDATE analysis_jobs SET status = 'pending', progress_percent = 0 WHERE status = 'running'")
                    .execute(&pool)
                    .await;
                
                // Defer heavy database maintenance & metadata repair pass to async background task
                let maintenance_pool = pool.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = sqlx::query(
                        "DELETE FROM media_tags WHERE tag_id = (SELECT id FROM tags WHERE name = 'Movie') \
                         AND media_item_id IN (SELECT media_item_id FROM media_files WHERE duration > 0 AND duration < 1800)"
                    )
                    .execute(&maintenance_pool)
                    .await;

                    if let Ok(pending_rows) = sqlx::query(
                        "SELECT id, file_path FROM media_files WHERE video_codec IS NULL OR video_codec = ''"
                    )
                    .fetch_all(&maintenance_pool)
                    .await {
                        for row in pending_rows {
                            use sqlx::Row;
                            let id: String = row.get("id");
                            let file_path: String = row.get("file_path");
                            let path = std::path::Path::new(&file_path);
                            if path.exists() {
                                let meta = scanner::extract_metadata(path).await;
                                let _ = sqlx::query(
                                    "UPDATE media_files SET duration = $1, resolution = $2, video_codec = $3, audio_codec = $4, \
                                     video_bitrate = $5, frame_rate = $6, audio_channels = $7, audio_language = $8, \
                                     audio_tracks = $9, embedded_subtitles = $10, color_space = $11, color_transfer = $12, \
                                     color_primaries = $13, video_profile = $14, video_level = $15, audio_sample_rate = $16 WHERE id = $17"
                                )
                                .bind(meta.duration)
                                .bind(&meta.resolution)
                                .bind(&meta.video_codec)
                                .bind(&meta.audio_codec)
                                .bind(meta.video_bitrate)
                                .bind(meta.frame_rate)
                                .bind(meta.audio_channels)
                                .bind(&meta.audio_language)
                                .bind(&meta.audio_tracks)
                                .bind(&meta.embedded_subtitles)
                                .bind(&meta.color_space)
                                .bind(&meta.color_transfer)
                                .bind(&meta.color_primaries)
                                .bind(&meta.video_profile)
                                .bind(meta.video_level)
                                .bind(&meta.audio_sample_rate)
                                .bind(&id)
                                .execute(&maintenance_pool)
                                .await;
                                
                                let item_id: Option<String> = sqlx::query_scalar(
                                    "SELECT media_item_id FROM media_files WHERE id = $1"
                                )
                                .bind(&id)
                                .fetch_optional(&maintenance_pool)
                                .await
                                .unwrap_or(None);

                                if let Some(ref mid) = item_id {
                                    let _ = scanner::check_and_clean_tags(&maintenance_pool, mid).await;
                                }
                            }
                        }
                    }

                    // Set-based Shorts tag maintenance (2 queries instead of 30k-60k per-item queries on startup)
                    let _ = sqlx::query("INSERT OR IGNORE INTO tags (id, name) VALUES ('tag_shorts', 'Shorts')")
                        .execute(&maintenance_pool)
                        .await;
                    let _ = sqlx::query(
                        "INSERT OR IGNORE INTO media_tags (media_item_id, tag_id) \
                         SELECT DISTINCT mf.media_item_id, (SELECT id FROM tags WHERE name = 'Shorts' LIMIT 1) \
                         FROM media_files mf WHERE mf.duration > 0 AND mf.duration < 1800"
                    )
                    .execute(&maintenance_pool)
                    .await;

                    // Auto-repair existing miniseries (`X of Y`, `XofY`) and numbered-episode-in-show-folder items
                    // so they immediately group under TV Shows and match TMDb series metadata
                    if let Ok(repaired_count) = scanner::repair_miniseries_and_numbered_episodes(&maintenance_pool).await {
                        if repaired_count > 0 {
                            tracing::info!("Re-parsed and grouped {} miniseries/episode item(s) into TV Shows", repaired_count);
                        }
                    }
                });

                // Startup auto-scan is handled cleanly once by the FS watcher loop below
                // (avoids duplicate concurrent startup scans racing on SQLite).

                // Spawn filesystem folder watcher thread (Critic D)
                let watcher_pool = pool.clone();
                let watcher_handle = handle.clone();
                let watched_path_item_watcher = watched_path_item.clone();
                tauri::async_runtime::spawn(async move {
                    use notify::{Watcher, RecursiveMode};
                    use std::collections::HashSet;

                    let (tx, rx) = std::sync::mpsc::channel();
                    let mut watcher = match notify::recommended_watcher(move |res| {
                        let _ = tx.send(res);
                    }) {
                        Ok(w) => w,
                        Err(e) => {
                            eprintln!("Failed to initialize directory watcher: {}", e);
                            return;
                        }
                    };

                    let mut watched_paths = HashSet::new();
                    let mut startup_scan_done = false;

                    loop {
                        // 1. Fetch current scanned paths from database
                        let scanned_paths_str: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scanned_paths'")
                            .fetch_optional(&watcher_pool)
                            .await
                            .unwrap_or(None);

                        if let Some(ref paths_str) = scanned_paths_str {
                            // Show short folder name / count only (never full paths that bloat tray width)
                            let short_paths: Vec<String> = paths_str
                                .split(',')
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                                .map(|p| {
                                    std::path::Path::new(p)
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(p)
                                        .to_string()
                                })
                                .collect();
                            let cleaned_paths = match short_paths.len() {
                                0 => "Watched: None".to_string(),
                                1 => {
                                    let name = &short_paths[0];
                                    let short = if name.chars().count() > 20 {
                                        format!("{}…", name.chars().take(19).collect::<String>())
                                    } else {
                                        name.clone()
                                    };
                                    format!("Watched: {}", short)
                                }
                                n => format!("Watched: {} folders", n),
                            };
                            let _ = watched_path_item_watcher.set_text(cleaned_paths);

                            let current_paths: HashSet<String> = paths_str.split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();

                            // Watch new paths
                            for path in &current_paths {
                                if !watched_paths.contains(path) {
                                    let std_path = std::path::Path::new(path);
                                    if std_path.exists()
                                        && watcher.watch(std_path, RecursiveMode::Recursive).is_ok() {
                                            watched_paths.insert(path.clone());
                                            println!("FS Watcher: Watching new path: {}", path);
                                        }
                                }
                            }

                            // Automatic startup scan: on first loop iteration after launch, scan all
                            // configured directories in the background to pick up media added while closed.
                            if !startup_scan_done && !current_paths.is_empty() {
                                startup_scan_done = true;
                                let startup_paths: Vec<String> = current_paths
                                    .iter()
                                    .filter(|p| std::path::Path::new(p.as_str()).exists())
                                    .cloned()
                                    .collect();
                                if !startup_paths.is_empty() {
                                    let app_clone = watcher_handle.clone();
                                    let pool_clone = watcher_pool.clone();
                                    tauri::async_runtime::spawn(async move {
                                        // Brief delay so UI finishes booting smoothly first
                                        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                                        let in_progress: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scan_in_progress'")
                                            .fetch_optional(&pool_clone)
                                            .await
                                            .unwrap_or(None);
                                        if in_progress.unwrap_or_default() == "true" {
                                            return;
                                        }
                                        let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'true')")
                                            .execute(&pool_clone)
                                            .await;
                                        for dir_path in startup_paths {
                                            tracing::info!("Startup Auto-Scan: scanning {}", dir_path);
                                            let _ = scanner::scan_directory(&app_clone, &pool_clone, &dir_path).await;
                                        }
                                        let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'false')")
                                            .execute(&pool_clone)
                                            .await;
                                        let _ = app_clone.emit("library-updated", ());
                                    });
                                }
                            }

                            // Unwatch removed paths
                            let to_remove: Vec<String> = watched_paths.iter()
                                .filter(|p| !current_paths.contains(*p))
                                .cloned()
                                .collect();
                            for path in to_remove {
                                let std_path = std::path::Path::new(&path);
                                let _ = watcher.unwatch(std_path);
                                watched_paths.remove(&path);
                                println!("FS Watcher: Unwatched path: {}", path);
                            }
                        } else {
                            // Settings were purged or empty, unwatch all paths
                            let _ = watched_path_item_watcher.set_text("Watched: None");
                            let to_remove: Vec<String> = watched_paths.iter().cloned().collect();
                            for path in to_remove {
                                let std_path = std::path::Path::new(&path);
                                let _ = watcher.unwatch(std_path);
                                watched_paths.remove(&path);
                                println!("FS Watcher: Unwatched path on purge: {}", path);
                            }
                        }

                        // 2. Check for file change events on the channel without blocking too long
                        let mut should_trigger_scan = false;
                        let mut trigger_path = String::new();

                        while let Ok(res) = rx.try_recv() {
                            match res {
                                Ok(event) => {
                                    // Match any event (Create, Remove, Modify, or Any other changes)
                                    for path in event.paths {
                                        // Ignore macOS/hidden temporary files starting with '.' or SQLite DB writes
                                        if let Some(filename) = path.file_name().and_then(|f| f.to_str()) {
                                            let fn_lower = filename.to_lowercase();
                                            if fn_lower.starts_with('.') 
                                                || fn_lower.contains("szklana_skryznka.db")
                                                || fn_lower.ends_with(".db")
                                                || fn_lower.ends_with(".db-wal")
                                                || fn_lower.ends_with(".db-shm")
                                                || fn_lower.ends_with(".db-journal") 
                                            {
                                                continue;
                                            }
                                        }
                                        let path_str = path.to_string_lossy();
                                        for watched in &watched_paths {
                                            if path_str.starts_with(watched) {
                                                should_trigger_scan = true;
                                                trigger_path = watched.clone();
                                            }
                                        }
                                    }
                                }
                                Err(e) => eprintln!("Watcher channel error: {:?}", e),
                            }
                        }

                        if should_trigger_scan && !trigger_path.is_empty() {
                            // Verify scan_in_progress is not true before launching scan
                            let in_progress: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scan_in_progress'")
                                .fetch_optional(&watcher_pool)
                                .await
                                .unwrap_or(None);

                            if in_progress.unwrap_or_default() != "true" {
                                println!("FS Watcher: Detected filesystem changes in {}. Triggering automatic background scan...", trigger_path);
                                let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'true')")
                                    .execute(&watcher_pool)
                                    .await;

                                let app_clone = watcher_handle.clone();
                                let pool_clone = watcher_pool.clone();
                                let path_clone = trigger_path.clone();

                                tauri::async_runtime::spawn(async move {
                                    let _ = scanner::scan_directory(&app_clone, &pool_clone, &path_clone).await;
                                    let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'false')")
                                        .execute(&pool_clone)
                                        .await;
                                    let _ = app_clone.emit("library-updated", ());
                                });
                            }
                        }

                        // Sleep 5 seconds before next poll
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                });

                // Spawn background worker thread for quality score processing
                let worker_pool = pool.clone();
                let worker_handle = handle.clone();
                let on_air_item_clone = on_air_item.clone();
                let up_next_item_clone = up_next_item.clone();
                let status_item_clone = status_item.clone();
                let progress_item_clone = progress_item.clone();
                let tmdb_status_item_clone = tmdb_status_item.clone();
                let tvdb_status_item_clone = tvdb_status_item.clone();
                let anilist_status_item_clone = anilist_status_item.clone();
                let omdb_status_item_clone = omdb_status_item.clone();
                let pause_scans_item_clone = pause_scans_item.clone();
                let offline_mode_item_clone = offline_mode_item.clone();
                let recent_1_clone = recent_1.clone();
                let recent_2_clone = recent_2.clone();
                let recent_3_clone = recent_3.clone();

                tauri::async_runtime::spawn(async move {
                    let mut last_poster_sweep: Option<std::time::Instant> = None;
                    let mut last_broadcast_tray_tick: Option<std::time::Instant> = None;
                    let mut poster_cooldowns: std::collections::HashMap<String, std::time::Instant> = std::collections::HashMap::new();
                    let mut last_api_fingerprint: (Option<String>, Option<String>) = (None, None);
                    let mut failed_av1_files: std::collections::HashSet<String> = std::collections::HashSet::new();
                    let mut attempted_auto_subs: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
                    let mut sub_quota_backoff_until: Option<std::time::Instant> = None;

                    // Startup self-heal: re-queue any files previously probed with missing ffmpeg/ffprobe
                    // (saved as lowercase 'unknown' with duration = 0) or affected by NaN->NULL VQS scores
                    // so Phase 1 + Phase 2 restore real duration & VQS automatically.
                    if let Ok(requeued) = sqlx::query(
                        "UPDATE media_files SET video_codec = 'Unknown', quality_score_done = 0 \
                         WHERE LOWER(COALESCE(video_codec, '')) = 'unknown' AND duration = 0"
                    )
                    .execute(&worker_pool)
                    .await
                    {
                        if requeued.rows_affected() > 0 {
                            tracing::info!(
                                "Self-heal: re-queued {} unprobed media file(s) for ffmpeg metadata & VQS analysis",
                                requeued.rows_affected()
                            );
                            let _ = sqlx::query(
                                "DELETE FROM analysis_jobs WHERE media_file_id IN \
                                 (SELECT id FROM media_files WHERE video_codec = 'Unknown' AND duration = 0)"
                            )
                            .execute(&worker_pool)
                            .await;
                        }
                    }

                    if let Ok(requeued_vqs) = sqlx::query(
                        "UPDATE media_files SET quality_score_done = 0 \
                         WHERE (quality_score IS NULL OR quality_score <= 0.0) AND quality_score_done = 1 AND duration > 0"
                    )
                    .execute(&worker_pool)
                    .await
                    {
                        if requeued_vqs.rows_affected() > 0 {
                            tracing::info!(
                                "Self-heal: re-queued {} media file(s) with NULL/0 VQS for fresh scoring",
                                requeued_vqs.rows_affected()
                            );
                            let _ = sqlx::query(
                                "DELETE FROM analysis_jobs WHERE media_file_id IN \
                                 (SELECT id FROM media_files WHERE (quality_score IS NULL OR quality_score <= 0.0) AND quality_score_done = 0)"
                            )
                            .execute(&worker_pool)
                            .await;
                        }
                    }

                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;

                        // Check Offline Mode & API Connection Statuses
                        let offline_val: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'offline_mode'")
                            .fetch_optional(&worker_pool)
                            .await
                            .unwrap_or(None);
                        let is_offline = offline_val.as_deref() == Some("true");
                        let _ = offline_mode_item_clone.set_checked(is_offline);

                        let tmdb_key = secrets::get_secret(&worker_pool, "tmdb_api_key").await;
                        let tvdb_key = secrets::get_secret(&worker_pool, "tvdb_api_key").await;
                        let anilist_key = secrets::get_secret(&worker_pool, "anilist_api_key").await;
                        let omdb_key = secrets::get_secret(&worker_pool, "omdb_api_key").await;

                        // If API keys changed (e.g. user just configured TMDb/OMDb), reset poster retry cooldowns
                        let current_api_fingerprint = (tmdb_key.clone(), omdb_key.clone());
                        if current_api_fingerprint != last_api_fingerprint {
                            last_api_fingerprint = current_api_fingerprint;
                            poster_cooldowns.clear();
                            last_poster_sweep = None;
                        }

                        let update_provider = |item: &MenuItem<tauri::Wry>, name: &str, configured: bool| {
                            if is_offline {
                                let _ = item.set_text(format!("{}: Offline", name));
                            } else if configured {
                                let _ = item.set_text(format!("{}: Connected", name));
                            } else {
                                let _ = item.set_text(format!("{}: Not Configured", name));
                            }
                        };
                        update_provider(&tmdb_status_item_clone, "TMDb", tmdb_key.as_deref().map(|k| !k.trim().is_empty()).unwrap_or(false));
                        update_provider(&tvdb_status_item_clone, "TheTVDB", tvdb_key.as_deref().map(|k| !k.trim().is_empty()).unwrap_or(false));
                        update_provider(&anilist_status_item_clone, "AniList", anilist_key.as_deref().map(|k| !k.trim().is_empty()).unwrap_or(false));
                        update_provider(&omdb_status_item_clone, "OMDb", omdb_key.as_deref().map(|k| !k.trim().is_empty()).unwrap_or(false));

                        // Update Live Broadcast ("On Air" & "Next") compact tray header every ~10 seconds
                        if last_broadcast_tray_tick.map(|t| t.elapsed() >= std::time::Duration::from_secs(10)).unwrap_or(true) {
                            last_broadcast_tray_tick = Some(std::time::Instant::now());
                            let now_utc = chrono::Utc::now();
                            let active_ch_id: String = sqlx::query_scalar("SELECT id FROM channels ORDER BY created_at ASC LIMIT 1")
                                .fetch_optional(&worker_pool)
                                .await
                                .ok()
                                .flatten()
                                .unwrap_or_else(|| "chan_default".to_string());
                            if let Ok(state) = playout::get_playout_state(&worker_pool, &active_ch_id, now_utc).await {
                                if let Some(ref active) = state.active_entry {
                                    let rem_min = (active.entry.end_time - now_utc).num_minutes().max(0);
                                    let short_title: String = if active.item_title.chars().count() > 22 {
                                        format!("{}…", active.item_title.chars().take(21).collect::<String>())
                                    } else {
                                        active.item_title.clone()
                                    };
                                    let label = format!("On Air: {} ({}m)", short_title, rem_min);
                                    let _ = on_air_item_clone.set_text(&label);
                                    if let Some(tray) = worker_handle.tray_by_id("main-tray") {
                                        let _ = tray.set_tooltip(Some(format!("Szklana Skryznka — {}", label)));
                                    }
                                } else {
                                    let _ = on_air_item_clone.set_text("Standby");
                                    if let Some(tray) = worker_handle.tray_by_id("main-tray") {
                                        let _ = tray.set_tooltip(Some("Szklana Skryznka — Standby"));
                                    }
                                }

                                if let Some(ref next) = state.next_entry {
                                    let start_hhmm = next.entry.start_time.with_timezone(&chrono::Local).format("%H:%M").to_string();
                                    let short_next: String = if next.item_title.chars().count() > 18 {
                                        format!("{}…", next.item_title.chars().take(17).collect::<String>())
                                    } else {
                                        next.item_title.clone()
                                    };
                                    let _ = up_next_item_clone.set_text(format!("Next: {} ({})", short_next, start_hhmm));
                                } else {
                                    let _ = up_next_item_clone.set_text("Next: None");
                                }
                            }
                        }

                        // Check if low resource mode/pause is enabled
                        let pause_scans: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'pause_background_scans'")
                            .fetch_optional(&worker_pool)
                            .await
                            .unwrap_or(None);
                        
                        let is_paused = pause_scans.unwrap_or_default() == "true";
                        let _ = pause_scans_item_clone.set_checked(is_paused);

                        // Update Recent Analyses list
                        if let Ok(recents) = sqlx::query(
                            "SELECT mi.id as item_id, mi.title, mf.quality_score \
                             FROM media_files mf \
                             JOIN media_items mi ON mf.media_item_id = mi.id \
                             WHERE mf.quality_score_done = 1 \
                             ORDER BY mf.created_at DESC LIMIT 3"
                        )
                        .fetch_all(&worker_pool)
                        .await {
                            let mut mappings = Vec::new();
                            for (idx, row) in recents.iter().enumerate() {
                                use sqlx::Row;
                                let item_id: String = row.get("item_id");
                                let title: String = row.get("title");
                                let score: f64 = row.get("quality_score");
                                let text = format!("{} (Score: {})", title, score.round() as i32);
                                
                                if idx == 0 {
                                    let _ = recent_1_clone.set_text(&text);
                                    mappings.push(("recent_1".to_string(), item_id));
                                } else if idx == 1 {
                                    let _ = recent_2_clone.set_text(&text);
                                    mappings.push(("recent_2".to_string(), item_id));
                                } else if idx == 2 {
                                    let _ = recent_3_clone.set_text(&text);
                                    mappings.push(("recent_3".to_string(), item_id));
                                }
                            }
                            
                            // Write mappings to shared RecentHistory state
                            {
                                let history = worker_handle.state::<RecentHistory>();
                                let mut items_guard = history.items.lock().unwrap_or_else(|e| e.into_inner());
                                *items_guard = mappings;
                            }
                        }

                        if is_paused {
                            let _ = status_item_clone.set_text("Scans Paused (Low Resource)");
                            let _ = progress_item_clone.set_text("");
                            continue;
                        }

                        // Check if library scan is currently in progress
                        let scan_in_progress: Option<String> = sqlx::query_scalar(
                            "SELECT value FROM settings WHERE key = 'scan_in_progress'"
                        )
                        .fetch_optional(&worker_pool)
                        .await
                        .unwrap_or(None);

                        if let Some(val) = scan_in_progress {
                            if val == "true" {
                                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                                continue;
                            }
                        }

                        // Check if Offline / Air-Gapped Mode is enabled (disables all outbound internet traffic)
                        let offline_mode = sqlx::query_scalar::<_, String>(
                            "SELECT value FROM settings WHERE key = 'offline_mode'"
                        )
                        .fetch_optional(&worker_pool)
                        .await
                        .unwrap_or(None)
                        .unwrap_or_default()
                            == "true";

                        // --- Stage 0 (Highest Priority): Fast concurrent online metadata re-check ---
                        // Runs BEFORE Pass 1 & Pass 2 quality analysis so posters, synopses, ratings,
                        // genres, and credits are populated first. Skipped completely in Offline Mode.
                        let sweep_due = !offline_mode && match last_poster_sweep {
                            None => true,
                            Some(last) => last.elapsed() >= std::time::Duration::from_secs(300),
                        };

                        if sweep_due {
                            let cooldown_window = std::time::Duration::from_secs(6 * 3600);
                            poster_cooldowns.retain(|_, ts| ts.elapsed() < cooldown_window);
                            let has_omdb_key = omdb_key.as_deref().map(|k| !k.trim().is_empty()).unwrap_or(false);

                            if let Ok(all_items) = sqlx::query(
                                "SELECT mi.id, mi.title, mi.media_type, mi.year, mi.runtime, mi.rating, \
                                        mi.synopsis, mi.poster_path, mi.backdrop_path, mi.rt_score, mi.imdb_score, mi.imdb_id, \
                                        (SELECT COUNT(*) FROM media_genres mg WHERE mg.media_item_id = mi.id) AS genre_cnt, \
                                        (SELECT COUNT(*) FROM media_directors md WHERE md.media_item_id = mi.id) AS dir_cnt, \
                                        (SELECT COUNT(*) FROM media_actors ma WHERE ma.media_item_id = mi.id) AS act_cnt \
                                 FROM media_items mi"
                            )
                            .fetch_all(&worker_pool)
                            .await {
                                use sqlx::Row;
                                let all_candidates: Vec<_> = all_items
                                    .into_iter()
                                    .filter_map(|row| {
                                        let id: String = row.get("id");
                                        if poster_cooldowns.contains_key(&id) {
                                            return None;
                                        }
                                        let poster_path: Option<String> = row.get("poster_path");
                                        let synopsis: Option<String> = row.get("synopsis");
                                        let imdb_score: Option<String> = row.get("imdb_score");
                                        let genre_cnt: i64 = row.get("genre_cnt");
                                        let dir_cnt: i64 = row.get("dir_cnt");
                                        let act_cnt: i64 = row.get("act_cnt");

                                        if !needs_metadata_backfill(
                                            poster_path.as_deref(),
                                            synopsis.as_deref(),
                                            imdb_score.as_deref(),
                                            genre_cnt,
                                            dir_cnt,
                                            act_cnt,
                                            has_omdb_key,
                                        ) {
                                            return None;
                                        }

                                        let title: String = row.get("title");
                                        let media_type: String = row.get("media_type");
                                        let year: Option<i32> = row.get("year");
                                        let runtime: Option<i32> = row.get("runtime");
                                        let rating: Option<f64> = row.get("rating");
                                        let backdrop_path: Option<String> = row.get("backdrop_path");
                                        let rt_score: Option<String> = row.get("rt_score");
                                        let imdb_id: Option<String> = row.get("imdb_id");
                                        Some((
                                            id, title, media_type, year, runtime, rating,
                                            synopsis, poster_path, backdrop_path, rt_score, imdb_score, imdb_id,
                                            genre_cnt, dir_cnt, act_cnt,
                                        ))
                                    })
                                    .collect();

                                let total_remaining = all_candidates.len();
                                let batch_size = 40;
                                let batch: Vec<_> = all_candidates.into_iter().take(batch_size).collect();

                                if batch.is_empty() {
                                    // Backlog completely cleared — proceed to quality analysis and wait 5 min before next routine check
                                    last_poster_sweep = Some(std::time::Instant::now());
                                } else {
                                    let _ = status_item_clone.set_text(format!("Refreshing metadata ({} remaining)...", total_remaining));

                                    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(4));
                                    let mut join_set = tokio::task::JoinSet::new();

                                    for (
                                        item_id, title, media_type, year, existing_runtime, existing_rating,
                                        existing_synopsis, existing_poster, existing_backdrop, existing_rt, existing_imdb, existing_imdb_id,
                                        genre_cnt, dir_cnt, act_cnt,
                                    ) in batch {
                                        let sem_clone = sem.clone();
                                        let pool_clone = worker_pool.clone();
                                        let handle_clone = worker_handle.clone();
                                        let tmdb_clone = tmdb_key.clone();
                                        let omdb_clone = omdb_key.clone();

                                        join_set.spawn(async move {
                                            let _permit = sem_clone.acquire_owned().await;
                                            let item_file_path: Option<String> = sqlx::query_scalar(
                                                "SELECT file_path FROM media_files WHERE media_item_id = $1 LIMIT 1"
                                            )
                                            .bind(&item_id)
                                            .fetch_optional(&pool_clone)
                                            .await
                                            .ok()
                                            .flatten();
                                            let mut online = scanner::fetch_online_metadata_with_path(
                                                &title,
                                                year,
                                                &media_type,
                                                tmdb_clone,
                                                omdb_clone,
                                                item_file_path.as_deref(),
                                            )
                                            .await;

                                            // Local reference catalog fallback for movies when online poster is missing
                                            if online.poster_path.is_none() && media_type == "Movie" {
                                                if let Ok(Some(ref_row)) = sqlx::query(
                                                    "SELECT synopsis, rating, poster_path, director, cast_actors FROM all_movies WHERE title = $1 LIMIT 1"
                                                )
                                                .bind(&title)
                                                .fetch_optional(&pool_clone)
                                                .await {
                                                    use sqlx::Row;
                                                    let syn: String = ref_row.get("synopsis");
                                                    let rat: f64 = ref_row.get("rating");
                                                    let pp: Option<String> = ref_row.get("poster_path");
                                                    let dir: String = ref_row.get("director");
                                                    let cast: String = ref_row.get("cast_actors");
                                                    if online.synopsis.trim().is_empty() { online.synopsis = syn; }
                                                    if online.rating <= 0.0 { online.rating = rat; }
                                                    online.poster_path = pp;
                                                    if online.directors.is_empty() && !dir.is_empty() {
                                                        online.directors = vec![dir];
                                                    }
                                                    if online.cast.is_empty() && !cast.is_empty() {
                                                        online.cast = cast.split(", ").map(|s| s.to_string()).collect();
                                                    }
                                                }
                                            }

                                            let mut updated = false;

                                            // Resolve poster only if currently missing/default/broken
                                            let final_poster = if needs_poster_backfill(existing_poster.as_deref()) {
                                                if let Some(ref remote_poster) = online.poster_path {
                                                    let trimmed = remote_poster.trim();
                                                    if !trimmed.is_empty() && trimmed != "N/A" && !trimmed.contains("no_poster") {
                                                        let local = scanner::download_poster_locally(&handle_clone, trimmed).await;
                                                        updated = true;
                                                        Some(local.unwrap_or_else(|| trimmed.to_string()))
                                                    } else {
                                                        existing_poster.clone()
                                                    }
                                                } else {
                                                    existing_poster.clone()
                                                }
                                            } else {
                                                existing_poster.clone()
                                            };

                                            // Resolve backdrop if missing/empty
                                            let final_backdrop = if existing_backdrop.as_deref().map(str::trim).unwrap_or("").is_empty() {
                                                if let Some(ref bd) = online.backdrop_path {
                                                    if !bd.trim().is_empty() {
                                                        updated = true;
                                                        Some(bd.clone())
                                                    } else { None }
                                                } else { None }
                                            } else {
                                                existing_backdrop.clone()
                                            };

                                            // Resolve synopsis if missing/placeholder
                                            let syn_missing = is_missing_synopsis(existing_synopsis.as_deref());
                                            let final_synopsis = if syn_missing && !is_missing_synopsis(Some(&online.synopsis)) {
                                                updated = true;
                                                Some(online.synopsis.clone())
                                            } else {
                                                existing_synopsis.clone()
                                            };

                                            // Resolve rating if currently missing/zero
                                            let final_rating = if existing_rating.unwrap_or(0.0) <= 0.0 && online.rating > 0.0 {
                                                updated = true;
                                                online.rating
                                            } else {
                                                existing_rating.unwrap_or(online.rating)
                                            };

                                            // Resolve runtime if currently 0/missing
                                            let final_runtime = if existing_runtime.unwrap_or(0) <= 0 {
                                                if let Some(rt) = online.runtime {
                                                    if rt > 0 { updated = true; Some(rt) } else { existing_runtime }
                                                } else { existing_runtime }
                                            } else {
                                                existing_runtime
                                            };

                                            // Resolve OMDb/IMDb/RT fields if currently missing/empty
                                            let final_rt = if existing_rt.as_deref().map(str::trim).unwrap_or("").is_empty() {
                                                if online.rt_score.as_deref().map(str::trim).map(|s| !s.is_empty()).unwrap_or(false) {
                                                    updated = true;
                                                    online.rt_score.clone()
                                                } else { existing_rt.clone() }
                                            } else { existing_rt.clone() };

                                            let final_imdb = if existing_imdb.as_deref().map(str::trim).unwrap_or("").is_empty() {
                                                if online.imdb_score.as_deref().map(str::trim).map(|s| !s.is_empty()).unwrap_or(false) {
                                                    updated = true;
                                                    online.imdb_score.clone()
                                                } else { existing_imdb.clone() }
                                            } else { existing_imdb.clone() };

                                            let final_imdb_id = if existing_imdb_id.as_deref().map(str::trim).unwrap_or("").is_empty() {
                                                if online.imdb_id.as_deref().map(str::trim).map(|s| !s.is_empty()).unwrap_or(false) {
                                                    updated = true;
                                                    online.imdb_id.clone()
                                                } else { existing_imdb_id.clone() }
                                            } else { existing_imdb_id.clone() };

                                            if updated {
                                                let _ = sqlx::query(
                                                    "UPDATE media_items SET poster_path = $1, backdrop_path = $2, synopsis = $3, \
                                                     rating = $4, runtime = COALESCE($5, runtime), rt_score = $6, imdb_score = $7, \
                                                     imdb_id = $8, updated_at = CURRENT_TIMESTAMP WHERE id = $9"
                                                )
                                                .bind(&final_poster)
                                                .bind(&final_backdrop)
                                                .bind(&final_synopsis)
                                                .bind(final_rating)
                                                .bind(final_runtime)
                                                .bind(&final_rt)
                                                .bind(&final_imdb)
                                                .bind(&final_imdb_id)
                                                .bind(&item_id)
                                                .execute(&pool_clone)
                                                .await;
                                            }

                                            // Backfill genres if missing
                                            if genre_cnt == 0 && !online.genres.is_empty() {
                                                for genre_name in &online.genres {
                                                    let mut genre_id: Option<String> = sqlx::query_scalar("SELECT id FROM genres WHERE name = $1")
                                                        .bind(genre_name).fetch_optional(&pool_clone).await.unwrap_or(None);
                                                    if genre_id.is_none() {
                                                        let new_id = format!("gen_{}", uuid::Uuid::new_v4());
                                                        if sqlx::query("INSERT INTO genres (id, name) VALUES ($1, $2)")
                                                            .bind(&new_id).bind(genre_name).execute(&pool_clone).await.is_ok() {
                                                            genre_id = Some(new_id);
                                                        }
                                                    }
                                                    if let Some(gid) = genre_id {
                                                        let _ = sqlx::query("INSERT OR IGNORE INTO media_genres (media_item_id, genre_id) VALUES ($1, $2)")
                                                            .bind(&item_id).bind(&gid).execute(&pool_clone).await;
                                                        updated = true;
                                                    }
                                                }
                                            }

                                            // Backfill directors if missing
                                            if dir_cnt == 0 && !online.directors.is_empty() {
                                                for dir_name in &online.directors {
                                                    let mut dir_id: Option<String> = sqlx::query_scalar("SELECT id FROM directors WHERE name = $1")
                                                        .bind(dir_name).fetch_optional(&pool_clone).await.unwrap_or(None);
                                                    if dir_id.is_none() {
                                                        let new_id = format!("dir_{}", uuid::Uuid::new_v4());
                                                        if sqlx::query("INSERT INTO directors (id, name) VALUES ($1, $2)")
                                                            .bind(&new_id).bind(dir_name).execute(&pool_clone).await.is_ok() {
                                                            dir_id = Some(new_id);
                                                        }
                                                    }
                                                    if let Some(did) = dir_id {
                                                        let _ = sqlx::query("INSERT OR IGNORE INTO media_directors (media_item_id, director_id) VALUES ($1, $2)")
                                                            .bind(&item_id).bind(&did).execute(&pool_clone).await;
                                                        updated = true;
                                                    }
                                                }
                                            }

                                            // Backfill actors if missing
                                            if act_cnt == 0 && !online.cast.is_empty() {
                                                for act_name in &online.cast {
                                                    let mut act_id: Option<String> = sqlx::query_scalar("SELECT id FROM actors WHERE name = $1")
                                                        .bind(act_name).fetch_optional(&pool_clone).await.unwrap_or(None);
                                                    if act_id.is_none() {
                                                        let new_id = format!("act_{}", uuid::Uuid::new_v4());
                                                        if sqlx::query("INSERT INTO actors (id, name) VALUES ($1, $2)")
                                                            .bind(&new_id).bind(act_name).execute(&pool_clone).await.is_ok() {
                                                            act_id = Some(new_id);
                                                        }
                                                    }
                                                    if let Some(aid) = act_id {
                                                        let _ = sqlx::query("INSERT OR IGNORE INTO media_actors (media_item_id, actor_id) VALUES ($1, $2)")
                                                            .bind(&item_id).bind(&aid).execute(&pool_clone).await;
                                                        updated = true;
                                                    }
                                                }
                                            }

                                            (item_id, updated)
                                        });
                                    }

                                    let mut updated_any = false;
                                    while let Some(res) = join_set.join_next().await {
                                        if let Ok((item_id, updated)) = res {
                                            poster_cooldowns.insert(item_id, std::time::Instant::now());
                                            if updated {
                                                updated_any = true;
                                            }
                                        }
                                    }

                                    if updated_any {
                                        let _ = worker_handle.emit("library-updated", ());
                                    }

                                    // If more items remain, immediately loop for the next metadata batch before any quality analysis
                                    if total_remaining <= batch_size {
                                        last_poster_sweep = Some(std::time::Instant::now());
                                    } else {
                                        continue;
                                    }
                                }
                            }
                        }

                        // --- Auto-enqueue any unanalyzed media files in one set-based SQL statement (uses idx_analysis_jobs_media_file_status) ---
                        let _ = sqlx::query(
                            "INSERT INTO analysis_jobs (id, media_file_id, file_path, job_type, status, progress_percent) \
                             SELECT 'job_' || lower(hex(randomblob(16))), mf.id, mf.file_path, 'full_quality_scan', 'pending', 0 \
                             FROM media_files mf \
                             WHERE (mf.quality_score_done = 0 OR mf.quality_score_done IS NULL) \
                               AND NOT EXISTS ( \
                                   SELECT 1 FROM analysis_jobs aj \
                                   WHERE aj.media_file_id = mf.id AND aj.status IN ('pending', 'running', 'completed') \
                               )"
                        )
                        .execute(&worker_pool)
                        .await;

                        // --- Stage 1: Query files pending Phase 1 (ffprobe metadata) ---
                        // A file is pending Phase 1 if its video_codec is 'Unknown' or NULL.
                        let pending_p1 = sqlx::query(
                            "SELECT id, file_path FROM media_files WHERE video_codec = 'Unknown' OR video_codec IS NULL LIMIT 5"
                        )
                        .fetch_all(&worker_pool)
                        .await;

                        if let Ok(p1_rows) = pending_p1 {
                            if !p1_rows.is_empty() {
                                for row in p1_rows {
                                    use sqlx::Row;
                                    let id: String = row.get("id");
                                    let file_path: String = row.get("file_path");

                                    let filename = std::path::Path::new(&file_path)
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(&file_path);

                                    tracing::info!("Background worker processing Phase 1 (ffprobe metadata) for: {}", file_path);
                                    let _ = status_item_clone.set_text(format!("Phase 1: Analyzing {}", filename));

                                    // Extract metadata
                                    let path = std::path::Path::new(&file_path);
                                    let meta = scanner::extract_metadata(path).await;

                                    // Calculate Pass 1 fast metadata score using unified 0–100 benchmark
                                    let initial_score = scanner::calculate_quality_score_from_meta(
                                        &file_path,
                                        &meta,
                                        None,
                                        None,
                                    );

                                    // Update database with ffprobe details and initial quality_score (done = 0)
                                    let _ = sqlx::query(
                                        "UPDATE media_files SET duration = $1, resolution = $2, video_codec = $3, audio_codec = $4, \
                                         video_bitrate = $5, frame_rate = $6, audio_channels = $7, audio_language = $8, \
                                         audio_tracks = $9, embedded_subtitles = $10, color_space = $11, color_transfer = $12, \
                                         color_primaries = $13, video_profile = $14, video_level = $15, audio_sample_rate = $16, \
                                         quality_score = $17, quality_score_done = 0 WHERE id = $18"
                                    )
                                    .bind(meta.duration)
                                    .bind(&meta.resolution)
                                    .bind(&meta.video_codec)
                                    .bind(&meta.audio_codec)
                                    .bind(meta.video_bitrate)
                                    .bind(meta.frame_rate)
                                    .bind(meta.audio_channels)
                                    .bind(&meta.audio_language)
                                    .bind(&meta.audio_tracks)
                                    .bind(&meta.embedded_subtitles)
                                    .bind(&meta.color_space)
                                    .bind(&meta.color_transfer)
                                    .bind(&meta.color_primaries)
                                    .bind(&meta.video_profile)
                                    .bind(meta.video_level)
                                    .bind(&meta.audio_sample_rate)
                                    .bind(initial_score)
                                    .bind(&id)
                                    .execute(&worker_pool)
                                    .await;

                                    // Update runtime on media_items if not set yet
                                    let item_id: Option<String> = sqlx::query_scalar(
                                        "SELECT media_item_id FROM media_files WHERE id = $1"
                                    )
                                    .bind(&id)
                                    .fetch_optional(&worker_pool)
                                    .await
                                    .unwrap_or(None);

                                    if let Some(item_id) = item_id {
                                        if meta.duration > 0 {
                                            let _ = sqlx::query(
                                                "UPDATE media_items SET runtime = $1 WHERE id = $2"
                                            )
                                            .bind(meta.duration)
                                            .bind(&item_id)
                                            .execute(&worker_pool)
                                            .await;
                                        }

                                        let _ = scanner::check_and_clean_tags(&worker_pool, &item_id).await;
                                    }
                                }
                                // Emit once per Phase 1 batch (not 5x per tick) to prevent IPC serialization storms
                                let _ = worker_handle.emit("library-updated", ());
                                continue;
                            }
                        }

                        // --- Stage 2: Yield automatically if a live HLS broadcast transcode is active ---
                        let is_transcoding_live = {
                            if let Some(transcoder) = worker_handle.try_state::<commands::TranscoderState>() {
                                let mut proc_lock = transcoder.process.lock().await;
                                if let Some(ref mut child) = *proc_lock {
                                    matches!(child.try_wait(), Ok(None))
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        };

                        if is_transcoding_live {
                            let _ = status_item_clone.set_text("Live Broadcast Active (Analysis Yielded)");
                            let _ = progress_item_clone.set_text("");
                            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                            continue;
                        }

                        // --- Stage 2: Pick next pending job from analysis_jobs queue ---
                        let next_job: Option<(String, String, String, String)> = sqlx::query_as(
                            "SELECT id, media_file_id, file_path, job_type FROM analysis_jobs WHERE status = 'pending' ORDER BY created_at ASC LIMIT 1"
                        )
                        .fetch_optional(&worker_pool)
                        .await
                        .unwrap_or(None);

                        if let Some((job_id, file_id, file_path, _job_type)) = next_job {
                            let filename = std::path::Path::new(&file_path)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(&file_path)
                                .to_string();

                            tracing::info!("Worker executing analysis job {}: {}", job_id, file_path);

                            // Mark running
                            let _ = sqlx::query("UPDATE analysis_jobs SET status = 'running', progress_percent = 0, updated_at = CURRENT_TIMESTAMP WHERE id = $1")
                                .bind(&job_id)
                                .execute(&worker_pool)
                                .await;

                            let _ = worker_handle.emit("analysis-job-progress", AnalysisProgressPayload {
                                job_id: job_id.clone(),
                                media_file_id: file_id.clone(),
                                filename: filename.clone(),
                                progress: 0,
                                stage: "Starting Analysis".to_string(),
                            });

                            let path = std::path::Path::new(&file_path);
                            let meta = scanner::extract_metadata(path).await;

                            // Run Phase 2 low-resource analysis (-vn loudness + 5 strategic keyframes)
                            let loudness = crate::media_engine::run_ffmpeg_ebur128(&file_path, meta.duration).await.ok();

                            let visual_score = evaluate_visual_quality(
                                &job_id,
                                &file_id,
                                &file_path,
                                meta.duration,
                                &filename,
                                &status_item_clone,
                                &progress_item_clone,
                                &worker_handle,
                                &worker_pool,
                            ).await;

                            let vmaf_score = visual_score;

                            let score = scanner::calculate_quality_score_from_meta(
                                &file_path,
                                &meta,
                                vmaf_score,
                                loudness,
                            );

                            // Calculate real content checksum off the Tokio worker thread (3 MB disk I/O)
                            let path_owned = std::path::PathBuf::from(&file_path);
                            let real_checksum = tokio::task::spawn_blocking(move || {
                                scanner::calculate_real_checksum(&path_owned).unwrap_or_default()
                            })
                            .await
                            .unwrap_or_default();

                            // Write final score, set quality_score_done = 1, and update all database fields to align with the new telemetry
                            let _ = sqlx::query(
                                "UPDATE media_files SET duration = $1, resolution = $2, video_codec = $3, audio_codec = $4, \
                                 video_bitrate = $5, frame_rate = $6, audio_channels = $7, audio_language = $8, \
                                 audio_tracks = $9, embedded_subtitles = $10, color_space = $11, color_transfer = $12, \
                                 color_primaries = $13, video_profile = $14, video_level = $15, audio_sample_rate = $16, \
                                 quality_score = $17, quality_score_done = 1, ebur128_loudness = $18, vmaf_score = $19, checksum = $20 WHERE id = $21"
                            )
                            .bind(meta.duration)
                            .bind(&meta.resolution)
                            .bind(&meta.video_codec)
                            .bind(&meta.audio_codec)
                            .bind(meta.video_bitrate)
                            .bind(meta.frame_rate)
                            .bind(meta.audio_channels)
                            .bind(&meta.audio_language)
                            .bind(&meta.audio_tracks)
                            .bind(&meta.embedded_subtitles)
                            .bind(&meta.color_space)
                            .bind(&meta.color_transfer)
                            .bind(&meta.color_primaries)
                            .bind(&meta.video_profile)
                            .bind(meta.video_level)
                            .bind(&meta.audio_sample_rate)
                            .bind(score)
                            .bind(loudness)
                            .bind(vmaf_score)
                            .bind(&real_checksum)
                            .bind(&file_id)
                            .execute(&worker_pool)
                            .await;

                            // Mark job completed
                            let _ = sqlx::query("UPDATE analysis_jobs SET status = 'completed', progress_percent = 100, updated_at = CURRENT_TIMESTAMP WHERE id = $1")
                                .bind(&job_id)
                                .execute(&worker_pool)
                                .await;

                            let _ = worker_handle.emit("analysis-job-progress", AnalysisProgressPayload {
                                job_id: job_id.clone(),
                                media_file_id: file_id.clone(),
                                filename: filename.clone(),
                                progress: 100,
                                stage: "Completed".to_string(),
                            });

                            // Emit targeted item update (and skip per-job O(N^2) full deduplication)
                            let updated_item_id: Option<String> = sqlx::query_scalar(
                                "SELECT media_item_id FROM media_files WHERE id = $1"
                            )
                            .bind(&file_id)
                            .fetch_optional(&worker_pool)
                            .await
                            .unwrap_or(None);
                            if let Some(uid) = updated_item_id {
                                let _ = worker_handle.emit("library-item-updated", uid);
                            } else {
                                let _ = worker_handle.emit("library-updated", ());
                            }

                            // Thermal/IO breather between files so background scoring stays silent
                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;

                            if let Some(tray) = worker_handle.tray_by_id("main-tray") {
                                let _ = tray.set_tooltip(Some("Szklana Skryznka: Idle".to_string()));
                            }
                            let _ = status_item_clone.set_text("Szklana Skryznka: Idle");
                            let _ = progress_item_clone.set_text("");
                        } else {
                            // --- Stage 3 (Idle): Automated legacy codec -> 10-bit AV1 conversion (tray-only) ---
                            let live_hls_active = if let Some(transcoder) = worker_handle.try_state::<commands::TranscoderState>() {
                                let mut proc_lock = transcoder.process.lock().await;
                                if let Some(ref mut child) = *proc_lock {
                                    child.try_wait().ok().flatten().is_none()
                                } else {
                                    false
                                }
                            } else {
                                false
                            };

                            let av1_opt_in = sqlx::query_scalar::<_, String>(
                                "SELECT value FROM settings WHERE key = 'auto_av1_legacy_convert'"
                            )
                            .fetch_optional(&worker_pool)
                            .await
                            .unwrap_or(None)
                            .unwrap_or_default()
                                == "true";

                            let mut converted_one = false;
                            if av1_opt_in && !live_hls_active {
                                if let Ok(legacy_rows) = sqlx::query(
                                    "SELECT id, file_path, video_codec, audio_codec, duration FROM media_files \
                                     WHERE video_codec IS NOT NULL AND video_codec != '' AND video_codec != 'Unknown' \
                                     AND duration > 0"
                                )
                                .fetch_all(&worker_pool)
                                .await {
                                    use sqlx::Row;
                                    let target_legacy = legacy_rows.into_iter().find_map(|row| {
                                        let id: String = row.get("id");
                                        if failed_av1_files.contains(&id) {
                                            return None;
                                        }
                                        let vcodec: String = row.get("video_codec");
                                        if !is_legacy_video_codec(&vcodec) {
                                            return None;
                                        }
                                        let file_path: String = row.get("file_path");
                                        if !std::path::Path::new(&file_path).exists() {
                                            return None;
                                        }
                                        let acodec: String = row.try_get("audio_codec").unwrap_or_default();
                                        let duration: i32 = row.get("duration");
                                        Some((id, file_path, acodec, duration))
                                    });

                                    if let Some((file_id, file_path, audio_codec, duration_sec)) = target_legacy {
                                        converted_one = true;
                                        match convert_legacy_file_to_av1(
                                            &worker_handle,
                                            &worker_pool,
                                            &file_id,
                                            &file_path,
                                            &audio_codec,
                                            duration_sec,
                                        )
                                        .await
                                        {
                                            Ok(Some(new_path)) => {
                                                tracing::info!("Idle AV1 conversion succeeded: {} -> {}", file_path, new_path);
                                                let _ = worker_handle.emit("library-updated", ());
                                            }
                                            Ok(None) => {
                                                tracing::info!("Idle AV1 conversion yielded to higher-priority activity: {}", file_path);
                                            }
                                            Err(err) => {
                                                tracing::warn!("Idle AV1 conversion failed for {}: {}", file_path, err);
                                                failed_av1_files.insert(file_id);
                                            }
                                        }
                                    }
                                }
                            }

                            // --- Stage 4 (Idle): Automated EN + FR best-subtitle fetcher (low-resource, quota-aware) ---
                            let mut fetched_sub = false;
                            let quota_paused = sub_quota_backoff_until
                                .map(|until| std::time::Instant::now() < until)
                                .unwrap_or(false);
                            if !offline_mode && !converted_one && !live_hls_active && !quota_paused {
                                let os_key = crate::secrets::get_secret(&worker_pool, "opensubtitles_api_key")
                                    .await
                                    .unwrap_or_default();
                                if !os_key.trim().is_empty() {
                                    if let Ok(rows) = sqlx::query(
                                        "SELECT mi.id, mi.title, mf.file_path, COALESCE(mf.embedded_subtitles, '') AS embedded_subtitles, \
                                         (SELECT GROUP_CONCAT(LOWER(s.language), ',') FROM subtitles s WHERE s.media_item_id = mi.id) AS ext_langs \
                                         FROM media_items mi \
                                         JOIN media_files mf ON mf.media_item_id = mi.id \
                                         GROUP BY mi.id \
                                         ORDER BY mi.created_at DESC"
                                    )
                                    .fetch_all(&worker_pool)
                                    .await
                                    {
                                        use sqlx::Row;
                                        let target_sub = rows.into_iter().find_map(|row| {
                                            let id: String = row.get("id");
                                            let title: String = row.get("title");
                                            let fpath: String = row.get("file_path");
                                            if !std::path::Path::new(&fpath).exists() {
                                                return None;
                                            }
                                            let embedded: String = row.try_get("embedded_subtitles").unwrap_or_default();
                                            let ext_langs: String = row.try_get::<Option<String>, _>("ext_langs").unwrap_or(None).unwrap_or_default();
                                            let combined = format!("{},{}", embedded.to_lowercase(), ext_langs.to_lowercase());
                                            let tokens: Vec<&str> = combined
                                                .split(|c: char| !c.is_ascii_alphanumeric())
                                                .filter(|t| !t.is_empty())
                                                .collect();
                                            let has_fr = tokens.iter().any(|t| matches!(*t, "fr" | "fre" | "fra" | "french"));
                                            let has_en = tokens.iter().any(|t| matches!(*t, "en" | "eng" | "english"));
                                            if !has_fr && !attempted_auto_subs.contains(&(id.clone(), "fr".to_string())) {
                                                return Some((id, title, "fr".to_string()));
                                            }
                                            if !has_en && !attempted_auto_subs.contains(&(id.clone(), "en".to_string())) {
                                                return Some((id, title, "en".to_string()));
                                            }
                                            None
                                        });

                                        if let Some((item_id, item_title, lang)) = target_sub {
                                            fetched_sub = true;
                                            let tray_msg = format!("Subtitles: Fetching {} for {}", lang.to_uppercase(), item_title);
                                            if let Some(tray) = worker_handle.tray_by_id("main-tray") {
                                                let _ = tray.set_tooltip(Some(tray_msg.clone()));
                                            }
                                            let _ = status_item_clone.set_text(tray_msg);

                                            match commands::search_opensubtitles_internal(&worker_pool, &item_id, &lang).await {
                                                Ok(results) => {
                                                    if let Some(best) = results.into_iter().find(|r| r.language == lang) {
                                                        match commands::download_opensubtitles_internal(&worker_pool, &item_id, best.file_id, &lang).await {
                                                            Ok(saved) => {
                                                                attempted_auto_subs.insert((item_id.clone(), lang.clone()));
                                                                tracing::info!(
                                                                    "Idle subtitle fetched ({}, score {}, hash={}): {} -> {}",
                                                                    lang.to_uppercase(), best.score, best.moviehash_match, item_title, saved
                                                                );
                                                                let _ = worker_handle.emit("library-updated", ());
                                                            }
                                                            Err(e) if e == "QUOTA_EXCEEDED" => {
                                                                tracing::info!("OpenSubtitles daily quota reached; pausing background subtitle fetcher for 12h.");
                                                                sub_quota_backoff_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(12 * 3600));
                                                            }
                                                            Err(e) => {
                                                                tracing::warn!("Idle subtitle download failed for {} ({}): {}", item_title, lang, e);
                                                            }
                                                        }
                                                    } else {
                                                        // Definitive no-results — avoid retrying until restart
                                                        attempted_auto_subs.insert((item_id.clone(), lang.clone()));
                                                    }
                                                }
                                                Err(e) if e == "QUOTA_EXCEEDED" => {
                                                    tracing::info!("OpenSubtitles API rate/quota reached; pausing background subtitle fetcher for 12h.");
                                                    sub_quota_backoff_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(12 * 3600));
                                                }
                                                Err(e) => {
                                                    tracing::warn!("Idle subtitle search failed for {} ({}): {}", item_title, lang, e);
                                                    let backoff_secs = if e.contains("403") || e.contains("401") { 3600 } else { 600 };
                                                    sub_quota_backoff_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(backoff_secs));
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            if !converted_one && !fetched_sub {
                                if let Some(tray) = worker_handle.tray_by_id("main-tray") {
                                    let _ = tray.set_tooltip(Some("Szklana Skryznka: Idle".to_string()));
                                }
                                let _ = status_item_clone.set_text("Szklana Skryznka: Idle");
                                let _ = progress_item_clone.set_text("");
                                // Back off when completely idle to keep background CPU < 1%
                                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                            } else {
                                if let Some(tray) = worker_handle.tray_by_id("main-tray") {
                                    let _ = tray.set_tooltip(Some("Szklana Skryznka: Idle".to_string()));
                                }
                                let _ = status_item_clone.set_text("Szklana Skryznka: Idle");
                                let _ = progress_item_clone.set_text("");
                                tokio::time::sleep(std::time::Duration::from_secs(if fetched_sub { 2 } else { 3 })).await;
                            }
                        }
                    }
                });

                  handle.manage(pool);
                  handle.manage(commands::TranscoderState {
                      process: tokio::sync::Mutex::new(None),
                      current_file: tokio::sync::Mutex::new(None),
                      playout_start_sec: std::sync::atomic::AtomicU64::new(0u64),
                      process_group_id: std::sync::atomic::AtomicI32::new(0i32),
                      is_launching: std::sync::atomic::AtomicBool::new(false),
                  });
                  handle.manage(RecentHistory {
                      items: std::sync::Mutex::new(Vec::new()),
                  });

                  let app_dir = handle.path().app_data_dir().unwrap();
                  let hls_dir = app_dir.join("hls_out");
                  let _ = std::fs::create_dir_all(&hls_dir);
                  commands::start_hls_server(hls_dir);

                  // Pre-warm FFmpeg binary & hardware H.264 encoder detection off the main/Tokio worker threads
                  // so the very first channel tune-in has zero encoder-probe latency.
                  tauri::async_runtime::spawn(async {
                      let _ = tokio::task::spawn_blocking(|| {
                          let _ = media_engine::find_ffmpeg();
                          let _ = media_engine::detect_hw_h264_encoder();
                      })
                      .await;
                  });
             });
             Ok(())
         })
         .on_menu_event(|app, event| {
             let id = event.id().0.as_str();
             if id == "tmdb_api_key" {
                 let _ = app.emit("menu-set-api-key", ());
             } else if id == "purge_database" {
                 let _ = app.emit("menu-purge-database", ());
             } else if id == "open" {
                 if let Some(window) = app.get_webview_window("main") {
                     let _ = window.show();
                     let _ = window.set_focus();
                 }
             } else if id == "quit" {
                 app.exit(0);
             } else if id == "open_web_player" {
                 use tauri_plugin_opener::OpenerExt;
                 let _ = app.opener().open_url("http://127.0.0.1:8098/player", None::<&str>);
             } else if id == "copy_lan_url" {
                 let lan_ip = std::net::UdpSocket::bind("0.0.0.0:0")
                     .and_then(|s| {
                         s.connect("8.8.8.8:80")?;
                         s.local_addr()
                     })
                     .map(|addr| addr.ip().to_string())
                     .unwrap_or_else(|_| "127.0.0.1".to_string());
                 let url = format!("http://{}:8098/player", lan_ip);
                 let url_for_clip = url.clone();
                 let handle = app.clone();
                 std::thread::spawn(move || {
                     let copied = copy_text_to_os_clipboard(&url_for_clip);
                     let msg = if copied {
                         format!("Copied LAN Stream URL: {}", url_for_clip)
                     } else {
                         format!("LAN Stream URL: {}", url_for_clip)
                     };
                     let _ = handle.emit("tray-toast", serde_json::json!({ "message": msg, "level": "success" }));
                 });
             } else if id == "open_tv_window" {
                 if let Some(win) = app.get_webview_window("tv-client") {
                     let _ = win.show();
                     let _ = win.set_focus();
                 } else {
                     let _ = tauri::WebviewWindowBuilder::new(
                         app,
                         "tv-client",
                         tauri::WebviewUrl::App("/?view=tv&channel=chan_default".into()),
                     )
                     .title("Szklana Skryznka - Live TV")
                     .inner_size(960.0, 540.0)
                     .resizable(true)
                     .build();
                 }
             } else if id == "stop_transcode" {
                 let handle = app.clone();
                 tauri::async_runtime::spawn(async move {
                     if let Some(state) = handle.try_state::<commands::TranscoderState>() {
                         let mut lock = state.process.lock().await;
                         transcoder::kill_transcoder_locked(&mut lock, &state.process_group_id).await;
                         let mut file_lock = state.current_file.lock().await;
                         *file_lock = None;
                     }
                     // Clean buffered HLS segments so browsers/monitor stop immediately
                     if let Ok(app_dir) = handle.path().app_data_dir() {
                         let hls_dir = app_dir.join("hls_out");
                         if hls_dir.exists() {
                             let _ = tokio::fs::remove_dir_all(&hls_dir).await;
                             let _ = tokio::fs::create_dir_all(&hls_dir).await;
                         }
                     }
                     let _ = handle.emit("transcode-stopped", ());
                     let _ = handle.emit("tray-toast", serde_json::json!({
                         "message": "Live broadcast & transcode stopped",
                         "level": "info"
                     }));
                 });
             } else if id == "scan_now" {
                 let handle = app.clone();
                 tauri::async_runtime::spawn(async move {
                     let pool = handle.state::<sqlx::SqlitePool>();
                     let paths_str: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scanned_paths'")
                         .fetch_optional(&*pool)
                         .await
                         .ok()
                         .flatten()
                         .unwrap_or_default();
                     let dirs: Vec<String> = paths_str
                         .split(',')
                         .map(|s| s.trim().to_string())
                         .filter(|s| !s.is_empty() && std::path::Path::new(s).is_dir())
                         .collect();
                     if dirs.is_empty() {
                         let _ = handle.emit("tray-toast", serde_json::json!({
                             "message": "No watched folders configured in Settings",
                             "level": "info"
                         }));
                         return;
                     }
                     let _ = handle.emit("tray-toast", serde_json::json!({
                         "message": format!("Scanning {} watched folder(s)...", dirs.len()),
                         "level": "info"
                     }));
                     for dir in dirs {
                         let _ = scanner::scan_directory(&handle, &pool, &dir).await;
                     }
                     let _ = handle.emit("library-updated", ());
                 });
             } else if id == "offline_mode" {
                 let handle = app.clone();
                 tauri::async_runtime::spawn(async move {
                     let pool = handle.state::<sqlx::SqlitePool>();
                     let val: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'offline_mode'")
                         .fetch_optional(&*pool)
                         .await
                         .unwrap_or(None);
                     let new_val = if val.as_deref() == Some("true") { "false" } else { "true" };
                     let is_now_offline = new_val == "true";
                     let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('offline_mode', $1)")
                         .bind(new_val)
                         .execute(&*pool)
                         .await;
                     let _ = handle.emit("offline-mode-changed", is_now_offline);
                     let _ = handle.emit("tray-toast", serde_json::json!({
                         "message": if is_now_offline { "Offline Mode enabled (no external requests)" } else { "Offline Mode disabled (online metadata active)" },
                         "level": "info"
                     }));
                 });
             } else if id == "pause_scans" {
                 let handle = app.clone();
                 tauri::async_runtime::spawn(async move {
                     let pool = handle.state::<sqlx::SqlitePool>();
                     let val: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'pause_background_scans'")
                         .fetch_optional(&*pool)
                         .await
                         .unwrap_or(None);
                     let new_val = if val.unwrap_or_default() == "true" { "false" } else { "true" };
                     let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('pause_background_scans', $1)")
                         .bind(new_val)
                         .execute(&*pool)
                         .await;
                 });
             } else if let Some(tab) = id.strip_prefix("nav_") {
                 if let Some(window) = app.get_webview_window("main") {
                     let _ = window.show();
                     let _ = window.set_focus();
                 }
                 let _ = app.emit("tray-navigate", tab);
             } else if id == "recent_1" || id == "recent_2" || id == "recent_3" {
                 let history = app.state::<RecentHistory>();
                 let item_id = {
                     let items = history.items.lock().unwrap_or_else(|e| e.into_inner());
                     items.iter().find(|(menu_id, _)| menu_id == id).map(|(_, item_id)| item_id.clone())
                 };

                 if let Some(item_id) = item_id {
                     if let Some(window) = app.get_webview_window("main") {
                         let _ = window.show();
                         let _ = window.set_focus();
                         let _ = app.emit("tray-navigate", "library");
                         let _ = app.emit("select-media-item", item_id);
                     }
                 }
             }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    // Main window: hide instead of destroy so the app stays alive in the tray/dock
                    api.prevent_close();
                    let _ = window.hide();
                } else {
                    // All other windows (tv-client, etc.) close and destroy normally so their
                    // audio / JavaScript stops immediately when the user closes them.
                    // No prevent_close needed — the default is to destroy.
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::scan_library,
            commands::stop_scan,
            commands::get_media,
            commands::get_media_by_id,
            commands::save_media,
            commands::delete_media,
            commands::get_subtitles,
            commands::get_media_subtitles,
            commands::read_subtitle_content,
            subtitles::auto_sync_subtitle,
            subtitles::save_subtitle_offset,
            commands::record_movie_played,
            commands::import_subtitle,
            commands::create_schedule,
            commands::update_schedule,
            commands::delete_schedule_entry,
            commands::update_schedule_entry_tracks,
            commands::apply_template,
            commands::get_current_program,
            commands::get_next_program,
            commands::start_channel,
            commands::get_channel_status,
            commands::run_diagnostics,
            commands::resolve_duplicate_title,
            commands::resolve_all_duplicate_titles,
            logging::log_frontend_error,
            logging::get_recent_logs,
            logging::open_logs_folder,
            commands::select_directory,
            commands::get_schedule_entries,
            commands::get_setting,
            commands::set_setting,
            commands::test_api_key,
            commands::purge_database,
            commands::get_smart_suggestions,
            commands::refresh_item_metadata,
            commands::open_app_window,
            commands::get_player_url,
            commands::quit_app,
            commands::select_custom_poster,
            commands::search_opensubtitles,
            commands::download_opensubtitles,
            commands::auto_download_best_subtitle,
            commands::select_subtitle_file,
            commands::get_watched_paths,
            commands::remove_watched_path,
            transcoder::start_transcode,
            transcoder::stop_transcode,
            transcoder::get_hls_status,
            commands::open_tv_window,
            commands::get_video_quality_score,
            commands::open_media,
            commands::read_media_metadata,
            commands::list_media_streams,
            commands::extract_media_thumbnail,
            commands::get_analysis_queue,
            commands::enqueue_media_analysis,
            commands::retry_failed_jobs,
            commands::clear_completed_jobs,
            // Watchlist
            commands::add_to_suggestion_watchlist,
            commands::get_suggestion_watchlist,
            commands::remove_from_suggestion_watchlist,
            // Channel management
            commands::create_channel,
            commands::delete_channel,
            // Playback history
            commands::get_playback_history,
            // Phase 2: Schedule Templates
            commands::get_schedule_templates,
            commands::create_schedule_template,
            commands::delete_schedule_template,
            // Phase 2: Watchlist → Schedule
            commands::add_watchlist_item_to_schedule,
            // Phase 2: Settings
            commands::get_all_settings,
            // Phase 3: Genre Heatmap
            commands::get_genre_heatmap,
            // Seasonal Theme Native Icons (Tray + Alt-Tab + macOS Dock/Cmd+Tab)
            os_icons::set_app_theme_icon,
            // Offline / Air-Gapped Mode artwork cacher
            commands::cache_all_remote_artwork,
            // Automatic Media Renaming (preview + apply)
            commands::preview_auto_rename_media,
            commands::apply_auto_rename_media,
            // Custom REST/JSON Metadata Database tester
            commands::test_custom_rest_provider
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit | tauri::RunEvent::ExitRequested { .. } = event {
                let app_data_opt = app_handle.path().app_data_dir().ok();
                commands::cleanup_orphaned_ffmpeg(app_data_opt.as_deref());
            }
        });
}

#[derive(serde::Serialize, Clone)]
pub struct AnalysisProgressPayload {
    pub job_id: String,
    pub media_file_id: String,
    pub filename: String,
    pub progress: i32,
    pub stage: String,
}

#[allow(clippy::too_many_arguments)]
async fn evaluate_visual_quality<R: tauri::Runtime>(
    job_id: &str,
    media_file_id: &str,
    file_path: &str,
    duration: i32,
    filename: &str,
    status_item: &MenuItem<R>,
    progress_item: &MenuItem<R>,
    app_handle: &tauri::AppHandle<R>,
    pool: &sqlx::SqlitePool,
) -> Option<f64> {
    if duration <= 0 {
        return None;
    }

    let mut total_blur = 0.0;
    let mut total_block = 0.0;
    let mut count = 0;

    // Low-resource strategic keyframe sampling (5 frames skipping intros & end credits)
    let sample_points: [f64; 5] = [0.15, 0.35, 0.50, 0.70, 0.85];
    for (idx, pct) in sample_points.iter().enumerate() {
        let timestamp = (duration as f64) * (*pct);

        let progress = (((idx + 1) as f64) / (sample_points.len() as f64) * 100.0) as i32;
        let tooltip = format!("Processing: {} ({}%)", filename, progress);
        if let Some(tray) = app_handle.tray_by_id("main-tray") {
            let _ = tray.set_tooltip(Some(tooltip));
        }

        // Render Unicode progress bar
        let filled_blocks = progress / 10;
        let empty_blocks = 10 - filled_blocks;
        let bar = format!("{}{} {}%", "█".repeat(filled_blocks as usize), "░".repeat(empty_blocks as usize), progress);
        let _ = status_item.set_text(format!("Processing: {}", filename));
        let _ = progress_item.set_text(bar);

        // Update database progress
        let _ = sqlx::query("UPDATE analysis_jobs SET progress_percent = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2")
            .bind(progress)
            .bind(job_id)
            .execute(pool)
            .await;

        let _ = app_handle.emit("analysis-job-progress", AnalysisProgressPayload {
            job_id: job_id.to_string(),
            media_file_id: media_file_id.to_string(),
            filename: filename.to_string(),
            progress,
            stage: "Visual Frame Sampling".to_string(),
        });

        // Run FFmpeg to parse blur and blocking artifacts for a single frame via media_engine
        if let Ok(metrics) = crate::media_engine::run_ffmpeg_frame_metrics(file_path, timestamp).await {
            total_blur += metrics.blur;
            total_block += metrics.block;
            count += 1;
        }

        // Brief cooldown between frames to keep CPU thermals and fan noise minimal
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }

    if count == 0 {
        return None;
    }

    let avg_blur = total_blur / (count as f64);
    let avg_block = total_block / (count as f64);

    // Map to scores out of 100
    // Higher blur -> lower score. Standard blur values: 0 (sharp) to 100 (blurry).
    let sharpness_score = (100.0 - avg_blur).clamp(0.0, 100.0);
    // Higher blockiness -> lower score. Blockiness is usually very low (0.0 to 5.0).
    let blockiness_score = (100.0 - (avg_block * 20.0)).clamp(0.0, 100.0);

    let visual_score = (sharpness_score * 0.6) + (blockiness_score * 0.4);
    Some(visual_score)
}

/// Returns true when a media item has no poster, uses the default placeholder,
/// or points to a local poster file that no longer exists on disk.
fn needs_poster_backfill(poster_path: Option<&str>) -> bool {
    match poster_path.map(str::trim) {
        None | Some("") | Some("N/A") => true,
        Some(p) if p.contains("no_poster") => true,
        Some(p) if p.starts_with("http://") || p.starts_with("https://") => false,
        Some(p) => !std::path::Path::new(p).exists(),
    }
}

fn is_missing_synopsis(synopsis: Option<&str>) -> bool {
    match synopsis.map(str::trim) {
        None | Some("") | Some("N/A") => true,
        Some(s) if s.to_lowercase().contains("no synopsis available") => true,
        _ => false,
    }
}

/// Returns true when an item is missing any key online metadata (poster, synopsis,
/// genres, credits, or IMDb score when OMDb is configured).
fn needs_metadata_backfill(
    poster_path: Option<&str>,
    synopsis: Option<&str>,
    imdb_score: Option<&str>,
    genre_cnt: i64,
    dir_cnt: i64,
    act_cnt: i64,
    has_omdb_key: bool,
) -> bool {
    if needs_poster_backfill(poster_path) || is_missing_synopsis(synopsis) {
        return true;
    }
    if genre_cnt == 0 || (dir_cnt == 0 && act_cnt == 0) {
        return true;
    }
    if has_omdb_key && imdb_score.map(str::trim).unwrap_or("").is_empty() {
        return true;
    }
    false
}

/// Returns true only for obsolete/legacy video codecs that benefit from
/// automated idle conversion to 10-bit AV1. Never touches AV1, HEVC, H.264, or VP9.
fn is_legacy_video_codec(video_codec: &str) -> bool {
    let c = video_codec.trim().to_lowercase();
    if c.is_empty()
        || c == "unknown"
        || c.contains("av1")
        || c.contains("hevc")
        || c.contains("h265")
        || c.contains("h.265")
        || c.contains("h264")
        || c.contains("h.264")
        || c.contains("avc")
        || c.contains("vp9")
    {
        return false;
    }
    const LEGACY_TOKENS: &[&str] = &[
        "mpeg1", "mpeg2", "mpeg4", "msmpeg", "xvid", "divx", "wmv", "vc1",
        "flv", "vp6", "vp7", "theora", "h263", "cinepak", "mjpeg", "rv40",
    ];
    LEGACY_TOKENS.iter().any(|tok| c.contains(tok))
}

fn should_copy_audio_for_av1(audio_codec: &str) -> bool {
    let a = audio_codec.trim().to_lowercase();
    const KEEP_AUDIO: &[&str] = &["aac", "opus", "flac", "eac3", "ac3", "dts", "truehd", "alac"];
    KEEP_AUDIO.iter().any(|tok| a.contains(tok))
}

fn format_eta(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}h {:02}m", seconds / 3600, (seconds % 3600) / 60)
    } else if seconds >= 60 {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    } else {
        format!("{}s", seconds)
    }
}

/// Converts a single legacy-codec media file to 10-bit SVT-AV1 (MKV) during idle time,
/// emitting `"av1-progress"` events for the menu bar tray only.
/// Returns:
/// - `Ok(Some(new_path))` when conversion + ffprobe verification + DB swap succeeded.
/// - `Ok(None)` when conversion yielded early (live playback started, scans paused, or scan active).
/// - `Err(msg)` when encoding or verification failed.
async fn convert_legacy_file_to_av1(
    app: &tauri::AppHandle,
    pool: &sqlx::SqlitePool,
    file_id: &str,
    src_path_str: &str,
    audio_codec: &str,
    duration_sec: i32,
) -> Result<Option<String>, String> {
    use tokio::io::{AsyncBufReadExt, BufReader};

    let src_path = std::path::Path::new(src_path_str);
    let parent = src_path
        .parent()
        .ok_or_else(|| "Source file has no parent directory".to_string())?;
    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid source filename".to_string())?;

    // Read user preference: keep original file on disk instead of deleting it after AV1 conversion
    let keep_original = sqlx::query_scalar::<_, String>(
        "SELECT value FROM settings WHERE key = 'av1_keep_original'"
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .map(|v| v != "false")
    .unwrap_or(true);

    // Write temp output outside watched library directories so the OS watcher never triggers a scan/kill loop
    let tmp_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("av1_tmp");
    let _ = tokio::fs::create_dir_all(&tmp_dir).await;
    let tmp_path = tmp_dir.join(format!("{}.av1.tmp.mkv", file_id));
    let mut final_path = parent.join(format!("{}.mkv", stem));
    // Avoid overwriting the original when keep_original is enabled or when another file exists at `<stem>.mkv`
    if (keep_original && final_path == src_path) || (final_path != src_path && final_path.exists()) {
        final_path = parent.join(format!("{}.av1.mkv", stem));
    }

    let ffmpeg = crate::media_engine::find_ffmpeg();
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.kill_on_drop(true);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-protocol_whitelist",
        "file",
        "-i",
        src_path_str,
        "-map",
        "0:v:0",
        "-map",
        "0:a?",
        "-map",
        "0:s?",
        "-c:v",
        "libsvtav1",
        "-pix_fmt",
        "yuv420p10le",
        "-crf",
        "28",
        "-preset",
        "6",
        "-svtav1-params",
        "lp=2",
        "-threads",
        "2",
    ]);

    if should_copy_audio_for_av1(audio_codec) {
        cmd.args(["-c:a", "copy"]);
    } else {
        cmd.args(["-c:a", "aac", "-b:a", "192k"]);
    }

    cmd.args([
        "-c:s",
        "copy",
        "-progress",
        "pipe:1",
        "-nostats",
        tmp_path.to_str().ok_or_else(|| "Non-UTF8 temp path".to_string())?,
    ]);

    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn ffmpeg for AV1 conversion: {}", e))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture ffmpeg progress stdout".to_string())?;
    let mut reader = BufReader::new(stdout).lines();

    let total_us = (duration_sec.max(1) as f64) * 1_000_000.0;
    let started_at = std::time::Instant::now();
    let mut last_emit = std::time::Instant::now() - std::time::Duration::from_secs(2);
    let mut last_yield_check = std::time::Instant::now();

    let _ = app.emit(
        "av1-progress",
        serde_json::json!({
            "file_path": src_path_str,
            "status": "encoding",
            "progress": 0u32,
            "eta_str": "Calculating..."
        }),
    );

    let mut yielded = false;
    while let Ok(Some(line)) = reader.next_line().await {
        if let Some(raw_us) = line.strip_prefix("out_time_us=") {
            if let Ok(out_us) = raw_us.trim().parse::<f64>() {
                if out_us >= 0.0 && last_emit.elapsed() >= std::time::Duration::from_secs(1) {
                    last_emit = std::time::Instant::now();
                    let frac = (out_us / total_us).clamp(0.0, 0.99);
                    let pct = (frac * 100.0).round() as u32;
                    let elapsed = started_at.elapsed().as_secs_f64();
                    let eta_str = if frac > 0.01 && elapsed > 2.0 {
                        let rem = ((elapsed / frac) - elapsed).max(0.0) as u64;
                        format_eta(rem)
                    } else {
                        "Calculating...".to_string()
                    };

                    let _ = app.emit(
                        "av1-progress",
                        serde_json::json!({
                            "file_path": src_path_str,
                            "status": "encoding",
                            "progress": pct,
                            "eta_str": eta_str
                        }),
                    );
                }
            }
        }

        // Periodically check if higher-priority work (live broadcast, pause, or library scan) started
        if last_yield_check.elapsed() >= std::time::Duration::from_secs(2) {
            last_yield_check = std::time::Instant::now();
            let paused = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = 'pause_background_scans'")
                .fetch_optional(pool)
                .await
                .unwrap_or(None)
                .unwrap_or_default()
                == "true";
            let scanning = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = 'scan_in_progress'")
                .fetch_optional(pool)
                .await
                .unwrap_or(None)
                .unwrap_or_default()
                == "true";
            let live_hls = if let Some(transcoder) = app.try_state::<commands::TranscoderState>() {
                let mut proc_lock = transcoder.process.lock().await;
                if let Some(ref mut c) = *proc_lock {
                    c.try_wait().ok().flatten().is_none()
                } else {
                    false
                }
            } else {
                false
            };

            if paused || scanning || live_hls {
                let _ = child.kill().await;
                let _ = child.wait().await;
                let _ = tokio::fs::remove_file(&tmp_path).await;
                yielded = true;
                break;
            }
        }
    }

    if yielded {
        return Ok(None);
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("ffmpeg wait error: {}", e))?;

    if !status.success() {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!("ffmpeg exited with status {}", status));
    }

    // Verify output file exists, is non-empty, and probes cleanly as AV1 with valid duration
    let tmp_meta = tokio::fs::metadata(&tmp_path)
        .await
        .map_err(|e| format!("Output file missing: {}", e))?;
    if tmp_meta.len() < 10_000 {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err("Converted AV1 file is unexpectedly tiny".to_string());
    }

    let probed = scanner::extract_metadata(&tmp_path).await;
    let max_duration_drift = (duration_sec / 20).max(10); // +/- 5% or 10s tolerance
    if !probed.video_codec.to_lowercase().contains("av1")
        || probed.duration <= 0
        || (probed.duration - duration_sec).abs() > max_duration_drift
    {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!(
            "Verification failed (codec={}, expected_dur={}s, actual_dur={}s)",
            probed.video_codec, duration_sec, probed.duration
        ));
    }

    // Safe replacement: stage across filesystems if needed, back up original before replacing,
    // verify DB update succeeds, and only then delete the backup.
    let backup_path = parent.join(format!("{}.orig.bak", stem));
    if final_path == src_path {
        tokio::fs::rename(src_path, &backup_path)
            .await
            .map_err(|e| format!("Failed to stage original backup: {}", e))?;
    }

    let move_res = match tokio::fs::rename(&tmp_path, &final_path).await {
        Ok(()) => Ok(()),
        Err(_) => {
            // Cross-device rename fallback: copy then remove tmp
            tokio::fs::copy(&tmp_path, &final_path)
                .await
                .map_err(|e| format!("Failed to copy finalized AV1 file: {}", e))
                .map(|_| {
                    let _ = std::fs::remove_file(&tmp_path);
                })
        }
    };
    if let Err(e) = move_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        if final_path == src_path && backup_path.exists() {
            let _ = tokio::fs::rename(&backup_path, src_path).await;
        }
        return Err(e);
    }

    let final_path_str = final_path.to_string_lossy().to_string();
    let new_size = tmp_meta.len() as i64;
    let new_score = scanner::calculate_quality_score_from_meta(&final_path_str, &probed, None, None);

    let db_res = sqlx::query(
        "UPDATE media_files SET file_path = $1, file_size = $2, duration = $3, resolution = $4, \
         video_codec = $5, audio_codec = $6, video_bitrate = $7, frame_rate = $8, audio_channels = $9, \
         audio_language = $10, audio_tracks = $11, embedded_subtitles = $12, color_space = $13, \
         color_transfer = $14, color_primaries = $15, video_profile = $16, video_level = $17, \
         audio_sample_rate = $18, quality_score = $19, quality_score_done = 0, vmaf_score = NULL, \
         ebur128_loudness = NULL WHERE id = $20"
    )
    .bind(&final_path_str)
    .bind(new_size)
    .bind(probed.duration)
    .bind(&probed.resolution)
    .bind(&probed.video_codec)
    .bind(&probed.audio_codec)
    .bind(probed.video_bitrate)
    .bind(probed.frame_rate)
    .bind(probed.audio_channels)
    .bind(&probed.audio_language)
    .bind(&probed.audio_tracks)
    .bind(&probed.embedded_subtitles)
    .bind(&probed.color_space)
    .bind(&probed.color_transfer)
    .bind(&probed.color_primaries)
    .bind(&probed.video_profile)
    .bind(probed.video_level)
    .bind(&probed.audio_sample_rate)
    .bind(new_score)
    .bind(file_id)
    .execute(pool)
    .await;

    if let Err(e) = db_res {
        // Roll back file swap on DB error so DB and disk never diverge
        let _ = tokio::fs::remove_file(&final_path).await;
        if final_path == src_path && backup_path.exists() {
            let _ = tokio::fs::rename(&backup_path, src_path).await;
        }
        return Err(format!("DB update failed after AV1 conversion: {}", e));
    }

    // DB updated cleanly — remove backup/original only when Keep Original File mode is disabled
    if !keep_original {
        if final_path == src_path {
            let _ = tokio::fs::remove_file(&backup_path).await;
        } else {
            let _ = tokio::fs::remove_file(src_path).await;
        }
    }

    // Clear old analysis job so Pass 2 re-verifies the new AV1 file
    let _ = sqlx::query("DELETE FROM analysis_jobs WHERE media_file_id = $1")
        .bind(file_id)
        .execute(pool)
        .await;

    let _ = app.emit(
        "av1-progress",
        serde_json::json!({
            "file_path": final_path_str,
            "status": "completed",
            "progress": 100u32,
            "eta_str": "Done"
        }),
    );

    Ok(Some(final_path_str))
}

#[cfg(test)]
mod poster_backfill_tests {
    use super::{
        format_eta, is_legacy_video_codec, needs_metadata_backfill, needs_poster_backfill,
        should_copy_audio_for_av1,
    };

    #[test]
    fn detects_missing_default_and_broken_posters() {
        assert!(needs_poster_backfill(None));
        assert!(needs_poster_backfill(Some("")));
        assert!(needs_poster_backfill(Some("   ")));
        assert!(needs_poster_backfill(Some("N/A")));
        assert!(needs_poster_backfill(Some("/no_poster42.png")));
        assert!(needs_poster_backfill(Some("/nonexistent/path/to/poster_99999.jpg")));
        assert!(!needs_poster_backfill(Some("https://image.tmdb.org/t/p/w500/abc.jpg")));
    }

    #[test]
    fn detects_missing_online_metadata_fields() {
        let valid_poster = Some("https://image.tmdb.org/t/p/w500/abc.jpg");
        let valid_syn = Some("A gripping sci-fi thriller.");
        // Fully populated item needs no backfill
        assert!(!needs_metadata_backfill(valid_poster, valid_syn, Some("8.5"), 2, 1, 5, true));
        // Missing synopsis triggers backfill even with a valid poster
        assert!(needs_metadata_backfill(valid_poster, None, Some("8.5"), 2, 1, 5, true));
        assert!(needs_metadata_backfill(valid_poster, Some("No synopsis available."), Some("8.5"), 2, 1, 5, true));
        // Missing genres or credits triggers backfill
        assert!(needs_metadata_backfill(valid_poster, valid_syn, Some("8.5"), 0, 1, 5, true));
        assert!(needs_metadata_backfill(valid_poster, valid_syn, Some("8.5"), 2, 0, 0, true));
        // Missing IMDb score triggers backfill only when OMDb is configured
        assert!(needs_metadata_backfill(valid_poster, valid_syn, None, 2, 1, 5, true));
        assert!(!needs_metadata_backfill(valid_poster, valid_syn, None, 2, 1, 5, false));
    }

    #[test]
    fn identifies_only_legacy_video_codecs_for_av1_conversion() {
        assert!(is_legacy_video_codec("mpeg4"));
        assert!(is_legacy_video_codec("mpeg2video"));
        assert!(is_legacy_video_codec("msmpeg4v3"));
        assert!(is_legacy_video_codec("xvid"));
        assert!(is_legacy_video_codec("divx"));
        assert!(is_legacy_video_codec("wmv3"));
        assert!(is_legacy_video_codec("flv1"));

        assert!(!is_legacy_video_codec("av1"));
        assert!(!is_legacy_video_codec("hevc"));
        assert!(!is_legacy_video_codec("h265"));
        assert!(!is_legacy_video_codec("h264"));
        assert!(!is_legacy_video_codec("vp9"));
        assert!(!is_legacy_video_codec("Unknown"));
        assert!(!is_legacy_video_codec(""));
    }

    #[test]
    fn audio_copy_and_eta_formatting_behave_correctly() {
        assert!(should_copy_audio_for_av1("aac"));
        assert!(should_copy_audio_for_av1("eac3"));
        assert!(should_copy_audio_for_av1("flac"));
        assert!(!should_copy_audio_for_av1("mp2"));
        assert!(!should_copy_audio_for_av1("wmav2"));
        assert_eq!(format_eta(42), "42s");
        assert_eq!(format_eta(125), "2m 05s");
        assert_eq!(format_eta(3725), "1h 02m");
    }
}
