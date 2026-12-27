use tauri::State;
use tauri::Manager;
use tauri::Emitter;
use serde::{Serialize, Deserialize};
use sqlx::{SqlitePool, Row};
use chrono::{DateTime, Utc, Duration};
use crate::models::{
    MediaItem, MediaItemDetails, MediaFile, Subtitle,
    ScheduleEntryDetails, PlayoutState, DiagnosticsReport, Channel, AnalysisJob
};
use crate::playout::get_playout_state;
use crate::scanner::scan_directory;
use crate::scheduler::generate_auto_schedule;
use tracing::info;
#[cfg(unix)]
extern crate libc;

// Wrap the pool inside State
pub type DbState<'a> = State<'a, SqlitePool>;

// ── Global now-playing state (shared between Tauri commands and the HLS server thread) ──
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NowPlayingAudioTrack {
    pub index: usize,
    pub label: String,
    pub lang:  String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NowPlayingSubtitle {
    pub id:    String,
    pub lang:  String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleStylePayload {
    pub size:       String,
    pub position:   String,
    pub color:      String,
    pub bg_enabled: bool,
}

impl Default for SubtitleStylePayload {
    fn default() -> Self {
        Self {
            size: "medium".to_string(),
            position: "bottom".to_string(),
            color: "#fde047".to_string(),
            bg_enabled: true,
        }
    }
}

static SUBTITLE_STYLE_GLOBAL: std::sync::OnceLock<std::sync::Mutex<SubtitleStylePayload>> =
    std::sync::OnceLock::new();

static APP_LANGUAGE_GLOBAL: std::sync::OnceLock<std::sync::Mutex<String>> =
    std::sync::OnceLock::new();

fn subtitle_style_global() -> &'static std::sync::Mutex<SubtitleStylePayload> {
    SUBTITLE_STYLE_GLOBAL.get_or_init(|| std::sync::Mutex::new(SubtitleStylePayload::default()))
}

fn app_language_global() -> &'static std::sync::Mutex<String> {
    APP_LANGUAGE_GLOBAL.get_or_init(|| std::sync::Mutex::new("en".to_string()))
}

fn update_subtitle_style_cache(key: &str, value: &str) {
    if key == "app_language" {
        if let Ok(mut l) = app_language_global().lock() {
            *l = if value.trim().eq_ignore_ascii_case("fr") { "fr".to_string() } else { "en".to_string() };
        }
        return;
    }
    if let Ok(mut s) = subtitle_style_global().lock() {
        match key {
            "sub_font_size" => s.size = value.to_string(),
            "sub_position" => s.position = value.to_string(),
            "sub_color" => s.color = value.to_string(),
            "sub_bg_enabled" => s.bg_enabled = value != "false",
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NowPlayingInfo {
    pub title:              String,
    pub media_type:         String,
    pub year:               Option<i32>,
    pub director:           Option<String>,
    pub synopsis:           Option<String>,
    pub poster_url:         Option<String>,   // HTTP URL reachable from the browser
    pub duration:           i32,              // total seconds
    pub position:           f64,              // playout_position_ms / 1000 at transcode start
    pub next_title:         Option<String>,
    pub next_year:          Option<i32>,
    pub started_at:         f64,              // unix timestamp (seconds) when transcode started
    pub audio_tracks:       Vec<NowPlayingAudioTrack>,
    pub active_audio_track: usize,
    pub subtitles:          Vec<NowPlayingSubtitle>,
    pub sub_style:          SubtitleStylePayload,
    pub app_lang:           String,
    #[serde(skip)]
    pub file_path:          String,
    #[serde(skip)]
    pub channel_id:         String,
}

static NOW_PLAYING: std::sync::OnceLock<std::sync::Mutex<Option<NowPlayingInfo>>> =
    std::sync::OnceLock::new();

static NOW_PLAYING_SUB_PATHS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
    std::sync::OnceLock::new();

static PLAYER_APP_HANDLE: std::sync::OnceLock<std::sync::Mutex<Option<tauri::AppHandle>>> =
    std::sync::OnceLock::new();

static ACTIVE_THEME_ICON_BYTES: std::sync::OnceLock<std::sync::Mutex<Option<Vec<u8>>>> =
    std::sync::OnceLock::new();

fn active_theme_icon_bytes() -> &'static std::sync::Mutex<Option<Vec<u8>>> {
    ACTIVE_THEME_ICON_BYTES.get_or_init(|| std::sync::Mutex::new(None))
}

fn now_playing_global() -> &'static std::sync::Mutex<Option<NowPlayingInfo>> {
    NOW_PLAYING.get_or_init(|| std::sync::Mutex::new(None))
}

fn now_playing_sub_paths() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    NOW_PLAYING_SUB_PATHS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn player_app_handle() -> &'static std::sync::Mutex<Option<tauri::AppHandle>> {
    PLAYER_APP_HANDLE.get_or_init(|| std::sync::Mutex::new(None))
}

pub fn set_now_playing(info: Option<NowPlayingInfo>) {
    if let Ok(mut guard) = now_playing_global().lock() {
        *guard = info;
    }
}

pub fn get_now_playing_json() -> String {
    let style = subtitle_style_global().lock().map(|g| g.clone()).unwrap_or_default();
    let app_lang = app_language_global().lock().map(|g| g.clone()).unwrap_or_else(|_| "en".to_string());
    let guard = now_playing_global().lock().ok();
    match guard.as_deref() {
        Some(Some(info)) => {
            let mut copy = info.clone();
            copy.sub_style = style;
            copy.app_lang = app_lang;
            serde_json::to_string(&copy).unwrap_or_else(|_| "{}".into())
        }
        _ => serde_json::json!({
            "title": "Live Stream", "media_type": "Broadcast", "year": null,
            "director": null, "synopsis": null, "poster_url": null, "duration": 0,
            "position": 0, "next_title": null, "next_year": null, "started_at": 0,
            "audio_tracks": [], "active_audio_track": 0, "subtitles": [],
            "sub_style": style, "app_lang": app_lang
        }).to_string(),
    }
}

fn parse_vtt_ts_secs(ts: &str) -> Option<f64> {
    let clean = ts.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.len() {
        3 => {
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let s: f64 = parts[2].parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + s)
        }
        2 => {
            let m: f64 = parts[0].parse().ok()?;
            let s: f64 = parts[1].parse().ok()?;
            Some(m * 60.0 + s)
        }
        _ => None,
    }
}

fn format_vtt_ts(secs: f64) -> String {
    let clamped = secs.max(0.0);
    let total_ms = (clamped * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    format!("{:02}:{:02}:{:02}.{:03}", h, m, s, ms)
}

/// Converts SRT or WebVTT content to WebVTT and shifts cue timestamps by `-offset_sec`
/// so browser `<track>` cues stay aligned with the live HLS transcode start position.
fn srt_to_webvtt_shifted(raw: &str, offset_sec: f64) -> String {
    let text = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::from("WEBVTT\n\n");
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(|l| l.trim_end()).collect();
        let Some(ts_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let ts_line = lines[ts_idx];
        let mut lr = ts_line.splitn(2, "-->");
        let (Some(start_raw), Some(end_rest)) = (lr.next(), lr.next()) else {
            continue;
        };
        let end_token = end_rest.split_whitespace().next().unwrap_or("");
        let (Some(start_s), Some(end_s)) = (parse_vtt_ts_secs(start_raw), parse_vtt_ts_secs(end_token)) else {
            continue;
        };
        if end_s <= offset_sec {
            continue;
        }
        let shifted_start = (start_s - offset_sec).max(0.0);
        let shifted_end = (end_s - offset_sec).max(shifted_start + 0.05);
        out.push_str(&format!("{} --> {}\n", format_vtt_ts(shifted_start), format_vtt_ts(shifted_end)));
        for body_line in &lines[ts_idx + 1..] {
            out.push_str(body_line);
            out.push('\n');
        }
        out.push('\n');
    }
    out
}


/// Enforces that privileged/mutating IPC commands can only be called from the `main` window
/// (defense-in-depth isolating the bare `tv-client` playback window).
fn require_main_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Unauthorized window for privileged command".to_string());
    }
    Ok(())
}

fn validate_scannable_directory(app: &tauri::AppHandle, raw_path: &str) -> Result<std::path::PathBuf, String> {
    let canonical = std::fs::canonicalize(raw_path)
        .map_err(|e| format!("Invalid directory path: {}", e))?;
    if !canonical.is_dir() {
        return Err("Selected path is not a directory".to_string());
    }
    // Reject filesystem root or home/app-data roots to prevent unrestricted asset:// scope escalation
    if canonical.parent().is_none() {
        return Err("Cannot scan filesystem root directory".to_string());
    }
    if let Ok(home) = app.path().home_dir() {
        if let Ok(home_canon) = std::fs::canonicalize(home) {
            if canonical == home_canon {
                return Err("Cannot scan entire home directory; select a specific media folder".to_string());
            }
        }
    }
    if let Ok(app_dir) = app.path().app_data_dir() {
        if let Ok(app_canon) = std::fs::canonicalize(app_dir) {
            if canonical == app_canon || canonical.starts_with(&app_canon) {
                return Err("Cannot scan application data directory".to_string());
            }
        }
    }
    Ok(canonical)
}

#[tauri::command]
pub async fn scan_library(window: tauri::WebviewWindow, app: tauri::AppHandle, pool: DbState<'_>, path: String) -> Result<String, String> {
    require_main_window(&window)?;
    let canonical = validate_scannable_directory(&app, &path)?;
    let path = canonical.to_string_lossy().to_string();
    info!("Tauri command scan_library invoked for path: {}", path);

    // Dynamically grant asset protocol read access to this validated watched directory
    let _ = app.asset_protocol_scope().allow_directory(&canonical, true);

    // Save scanned path to SQLite settings
    let existing_paths: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scanned_paths'")
        .fetch_optional(&*pool)
        .await
        .unwrap_or(None);

    let new_paths = match existing_paths {
        Some(paths) => {
            let mut list: Vec<String> = paths.split(',').map(|s| s.to_string()).collect();
            if !list.contains(&path) {
                list.push(path.clone());
            }
            list.join(",")
        }
        None => path.clone(),
    };

    let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scanned_paths', $1)")
        .bind(&new_paths)
        .execute(&*pool)
        .await;

    let res = scan_directory(&app, &pool, &path).await;

    // Run second-layer database deduplication immediately after scan!
    if let Err(e) = crate::scanner::run_second_layer_deduplication(&pool).await {
        tracing::warn!("Post-scan second-layer deduplication failed: {}", e);
    }
    
    // Ensure scan_in_progress is set to false on completion or error
    let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'false')")
        .execute(&*pool)
        .await;

    match res {
        Ok((scanned, duplicates)) => Ok(format!(
            "Scan completed. Successfully cataloged {} files. Skipped {} duplicates.",
            scanned, duplicates
        )),
        Err(e) => Err(format!("Scan failed: {}", e)),
    }
}

#[tauri::command]
pub async fn stop_scan(window: tauri::WebviewWindow, pool: DbState<'_>) -> Result<(), String> {
    require_main_window(&window)?;
    info!("stop_scan invoked by user.");
    sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_stop_requested', 'true')")
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_analysis_queue(pool: DbState<'_>) -> Result<Vec<AnalysisJob>, String> {
    let jobs: Vec<AnalysisJob> = sqlx::query_as::<_, AnalysisJob>(
        "SELECT * FROM analysis_jobs ORDER BY CASE status WHEN 'running' THEN 1 WHEN 'pending' THEN 2 WHEN 'failed' THEN 3 ELSE 4 END, created_at DESC LIMIT 100"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(jobs)
}

#[tauri::command]
pub async fn enqueue_media_analysis(pool: DbState<'_>, media_file_id: String) -> Result<(), String> {
    info!("Enqueuing media analysis for file: {}", media_file_id);
    let file: Option<(String,)> = sqlx::query_as(
        "SELECT file_path FROM media_files WHERE id = $1"
    )
    .bind(&media_file_id)
    .fetch_optional(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    if let Some((path,)) = file {
        let job_id = format!("job_{}", uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO analysis_jobs (id, media_file_id, file_path, job_type, status, progress_percent) \
             VALUES ($1, $2, $3, 'full_quality_scan', 'pending', 0)"
        )
        .bind(&job_id)
        .bind(&media_file_id)
        .bind(&path)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;

        // Reset quality_score_done to trigger re-scan in UI
        let _ = sqlx::query("UPDATE media_files SET quality_score_done = 0 WHERE id = $1")
            .bind(&media_file_id)
            .execute(&*pool)
            .await;
    } else {
        return Err("Media file not found".to_string());
    }

    Ok(())
}

#[tauri::command]
pub async fn retry_failed_jobs(pool: DbState<'_>) -> Result<(), String> {
    info!("Retrying failed analysis jobs");
    sqlx::query(
        "UPDATE analysis_jobs SET status = 'pending', progress_percent = 0, error_message = NULL, updated_at = CURRENT_TIMESTAMP WHERE status = 'failed'"
    )
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub async fn clear_completed_jobs(pool: DbState<'_>) -> Result<(), String> {
    sqlx::query("DELETE FROM analysis_jobs WHERE status = 'completed'")
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub async fn get_media(pool: DbState<'_>) -> Result<Vec<MediaItemDetails>, String> {
    use std::collections::HashMap;

    // 7 bulk queries (O(1) query count regardless of library size — eliminates 1+6N N+1 storm)
    let items: Vec<MediaItem> = sqlx::query_as::<_, MediaItem>(
        "SELECT * FROM media_items ORDER BY created_at DESC"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let all_files: Vec<MediaFile> = sqlx::query_as::<_, MediaFile>("SELECT * FROM media_files")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut files_map: HashMap<String, Vec<MediaFile>> = HashMap::new();
    for f in all_files {
        files_map.entry(f.media_item_id.clone()).or_default().push(f);
    }

    let all_subs: Vec<Subtitle> = sqlx::query_as::<_, Subtitle>("SELECT * FROM subtitles")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut subs_map: HashMap<String, Vec<Subtitle>> = HashMap::new();
    for s in all_subs {
        subs_map.entry(s.media_item_id.clone()).or_default().push(s);
    }

    let mut genres_map: HashMap<String, Vec<String>> = HashMap::new();
    for row in sqlx::query("SELECT mg.media_item_id, g.name FROM genres g JOIN media_genres mg ON g.id = mg.genre_id")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?
    {
        genres_map.entry(row.get::<String, _>(0)).or_default().push(row.get::<String, _>(1));
    }

    let mut tags_map: HashMap<String, Vec<String>> = HashMap::new();
    for row in sqlx::query("SELECT mt.media_item_id, t.name FROM tags t JOIN media_tags mt ON t.id = mt.tag_id")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?
    {
        tags_map.entry(row.get::<String, _>(0)).or_default().push(row.get::<String, _>(1));
    }

    let mut actors_map: HashMap<String, Vec<String>> = HashMap::new();
    for row in sqlx::query("SELECT ma.media_item_id, a.name FROM actors a JOIN media_actors ma ON a.id = ma.actor_id")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?
    {
        actors_map.entry(row.get::<String, _>(0)).or_default().push(row.get::<String, _>(1));
    }

    let mut directors_map: HashMap<String, Vec<String>> = HashMap::new();
    for row in sqlx::query("SELECT md.media_item_id, d.name FROM directors d JOIN media_directors md ON d.id = md.director_id")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?
    {
        directors_map.entry(row.get::<String, _>(0)).or_default().push(row.get::<String, _>(1));
    }

    let details = items
        .into_iter()
        .map(|item| {
            let id = &item.id;
            let files = files_map.remove(id).unwrap_or_default();
            let subtitles = subs_map.remove(id).unwrap_or_default();
            let genres = genres_map.remove(id).unwrap_or_default();
            let tags = tags_map.remove(id).unwrap_or_default();
            let actors = actors_map.remove(id).unwrap_or_default();
            let directors = directors_map.remove(id).unwrap_or_default();
            MediaItemDetails {
                item,
                files,
                subtitles,
                genres,
                tags,
                actors,
                directors,
            }
        })
        .collect();

    Ok(details)
}

#[tauri::command]
pub async fn save_media(pool: DbState<'_>, details: MediaItemDetails) -> Result<String, String> {
    // 1. Upsert MediaItem (supports both editing existing items and bulk CSV import)
    let cap_title = crate::scanner::capitalize_title(&details.item.title);
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO media_items (id, title, original_title, media_type, year, runtime, synopsis, rating, \
         poster_path, backdrop_path, created_at, updated_at, rt_score, imdb_score, imdb_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) \
         ON CONFLICT(id) DO UPDATE SET \
         title = excluded.title, original_title = excluded.original_title, media_type = excluded.media_type, \
         year = excluded.year, runtime = excluded.runtime, synopsis = excluded.synopsis, rating = excluded.rating, \
         poster_path = excluded.poster_path, backdrop_path = excluded.backdrop_path, updated_at = excluded.updated_at, \
         rt_score = excluded.rt_score, imdb_score = excluded.imdb_score, imdb_id = excluded.imdb_id"
    )
    .bind(&details.item.id)
    .bind(&cap_title)
    .bind(&details.item.original_title)
    .bind(&details.item.media_type)
    .bind(details.item.year)
    .bind(details.item.runtime)
    .bind(&details.item.synopsis)
    .bind(details.item.rating)
    .bind(&details.item.poster_path)
    .bind(&details.item.backdrop_path)
    .bind(&now)
    .bind(&now)
    .bind(&details.item.rt_score)
    .bind(&details.item.imdb_score)
    .bind(&details.item.imdb_id)
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    // 2. Refresh genres
    sqlx::query("DELETE FROM media_genres WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;

    for genre_name in &details.genres {
        let genre_id: Option<String> = sqlx::query_scalar("SELECT id FROM genres WHERE name = $1")
            .bind(genre_name)
            .fetch_optional(&*pool)
            .await
            .map_err(|e| e.to_string())?;

        let gid = match genre_id {
            Some(id) => id,
            None => {
                let new_id = format!("gen_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO genres (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(genre_name)
                    .execute(&*pool)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT INTO media_genres (media_item_id, genre_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(gid)
            .execute(&*pool)
            .await
            .map_err(|e| e.to_string())?;
    }

    // 3. Refresh tags
    sqlx::query("DELETE FROM media_tags WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;

    for tag_name in &details.tags {
        let tag_id: Option<String> = sqlx::query_scalar("SELECT id FROM tags WHERE name = $1")
            .bind(tag_name)
            .fetch_optional(&*pool)
            .await
            .map_err(|e| e.to_string())?;

        let tid = match tag_id {
            Some(id) => id,
            None => {
                let new_id = format!("tag_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO tags (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(tag_name)
                    .execute(&*pool)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT INTO media_tags (media_item_id, tag_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(tid)
            .execute(&*pool)
            .await
            .map_err(|e| e.to_string())?;
    }

    // 4. Refresh directors
    sqlx::query("DELETE FROM media_directors WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;

    for dir_name in &details.directors {
        let director_id: Option<String> = sqlx::query_scalar("SELECT id FROM directors WHERE name = $1")
            .bind(dir_name)
            .fetch_optional(&*pool)
            .await
            .map_err(|e| e.to_string())?;

        let did = match director_id {
            Some(id) => id,
            None => {
                let new_id = format!("dir_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO directors (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(dir_name)
                    .execute(&*pool)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT INTO media_directors (media_item_id, director_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(did)
            .execute(&*pool)
            .await
            .map_err(|e| e.to_string())?;
    }

    // 5. Refresh actors (cast)
    sqlx::query("DELETE FROM media_actors WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;

    for actor_name in &details.actors {
        let actor_id: Option<String> = sqlx::query_scalar("SELECT id FROM actors WHERE name = $1")
            .bind(actor_name)
            .fetch_optional(&*pool)
            .await
            .map_err(|e| e.to_string())?;

        let aid = match actor_id {
            Some(id) => id,
            None => {
                let new_id = format!("act_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO actors (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(actor_name)
                    .execute(&*pool)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT INTO media_actors (media_item_id, actor_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(aid)
            .execute(&*pool)
            .await
            .map_err(|e| e.to_string())?;
    }

    // Run automated tag cleaning rules (Shorts / Movie / Animation duration validations)
    let _ = crate::scanner::check_and_clean_tags(&pool, &details.item.id).await;
 
    // Run second-layer database deduplication after saving to instantly merge any matching IMDb IDs!
    if let Err(e) = crate::scanner::run_second_layer_deduplication(&pool).await {
        tracing::warn!("Post-save second-layer deduplication failed: {}", e);
    }

    Ok("Media item metadata saved successfully".to_string())
}

#[tauri::command]
pub async fn delete_media(window: tauri::WebviewWindow, pool: DbState<'_>, id: String) -> Result<String, String> {
    require_main_window(&window)?;
    sqlx::query("DELETE FROM media_items WHERE id = $1")
        .bind(&id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok("Media item and associated files deleted".to_string())
}

#[tauri::command]
pub async fn get_subtitles(pool: DbState<'_>, media_item_id: String) -> Result<Vec<Subtitle>, String> {
    sqlx::query_as::<_, Subtitle>("SELECT * FROM subtitles WHERE media_item_id = $1")
        .bind(&media_item_id)
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())
}

/// Reads a subtitle file safely, enforcing canonical regular file, allowed subtitle extension,
/// and a strict 5 MB read cap, while supporting UTF-8 (with BOM) and Latin-1 / Windows-1252.
fn read_subtitle_file_tolerant(path: &std::path::Path) -> Result<String, String> {
    use std::io::Read;
    const MAX_SUBTITLE_BYTES: u64 = 5 * 1024 * 1024;
    let canonical = std::fs::canonicalize(path).map_err(|e| format!("Invalid subtitle path: {}", e))?;
    if !canonical.is_file() {
        return Err("Subtitle path is not a regular file".to_string());
    }
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa" | "sub") {
        return Err("Unsupported subtitle file extension".to_string());
    }
    let file = std::fs::File::open(&canonical).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_SUBTITLE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if (bytes.len() as u64) > MAX_SUBTITLE_BYTES {
        return Err("Subtitle file exceeds 5 MB safety limit".to_string());
    }
    match String::from_utf8(bytes) {
        Ok(s) => Ok(s),
        Err(e) => {
            let raw = e.into_bytes();
            Ok(raw.into_iter().map(|b| b as char).collect())
        }
    }
}

fn is_text_subtitle_codec(codec: &str) -> bool {
    let c = codec.trim().to_lowercase();
    matches!(
        c.as_str(),
        "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text" | "utf8" | "ttml" | "microdvd" | "jacosub" | "sami"
    )
}

/// Per-cache-key singleflight locks using `Weak` references so completed keys auto-evict cleanly.
fn subtitle_extract_locks() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::sync::Weak<tokio::sync::Mutex<()>>>> {
    static LOCKS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::sync::Weak<tokio::sync::Mutex<()>>>>> = std::sync::OnceLock::new();
    LOCKS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn resolve_subtitle_cache_dir() -> std::path::PathBuf {
    let base = player_app_handle()
        .lock()
        .ok()
        .and_then(|h| h.as_ref().and_then(|app| app.path().app_data_dir().ok()))
        .unwrap_or_else(std::env::temp_dir);
    let cache_dir = base.join("sub_cache");
    let _ = std::fs::create_dir_all(&cache_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&cache_dir, std::fs::Permissions::from_mode(0o700));
    }
    cache_dir
}

/// Evicts oldest cached subtitle files if cache exceeds 200 files or 50 MB.
fn prune_subtitle_cache_dir(cache_dir: &std::path::Path) {
    const MAX_FILES: usize = 200;
    const MAX_BYTES: u64 = 50 * 1024 * 1024;
    let Ok(entries) = std::fs::read_dir(cache_dir) else { return; };
    let mut files: Vec<(std::path::PathBuf, u64, std::time::SystemTime)> = Vec::new();
    let mut total_bytes: u64 = 0;
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                let len = meta.len();
                let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                total_bytes = total_bytes.saturating_add(len);
                files.push((p, len, mtime));
            }
        }
    }
    if files.len() <= MAX_FILES && total_bytes <= MAX_BYTES {
        return;
    }
    files.sort_by_key(|(_, _, mtime)| *mtime);
    let mut count = files.len();
    for (p, len, _) in files {
        if count <= MAX_FILES && total_bytes <= MAX_BYTES {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            count = count.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(len);
        }
    }
}

/// Extracts an embedded text subtitle stream (`0:s:<idx>`) from an MKV/MP4 container
/// using FFmpeg with a 45s timeout (needed for multi-GB BluRay MKVs), singleflight
/// deduplication, and private bounded disk caching so repeat reads across OnAir,
/// TvClient, and Web Player are instant.
async fn extract_embedded_subtitle_cached(path: &str, idx: usize) -> Result<String, String> {
    use sha2::{Digest, Sha256};

    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    hasher.update(file_size.to_le_bytes());
    hasher.update(idx.to_le_bytes());
    let cache_key = format!("{:x}", hasher.finalize());
    let short_key = cache_key[..24].to_string();

    let cache_dir = resolve_subtitle_cache_dir();
    let cache_file = cache_dir.join(format!("{}.srt", short_key));

    // Fast path: already cached on disk
    if cache_file.exists() {
        if let Ok(cached) = std::fs::read_to_string(&cache_file) {
            if !cached.trim().is_empty() {
                return Ok(cached);
            }
        }
    }

    // Singleflight lock per (path, file_size, stream_idx); prune dead Weak entries automatically
    let key_lock = {
        let mut map = subtitle_extract_locks()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        map.retain(|_, weak| weak.strong_count() > 0);
        if let Some(existing) = map.get(&short_key).and_then(|w| w.upgrade()) {
            existing
        } else {
            let arc = std::sync::Arc::new(tokio::sync::Mutex::new(()));
            map.insert(short_key, std::sync::Arc::downgrade(&arc));
            arc
        }
    };
    let _guard = key_lock.lock().await;

    // Re-check after acquiring lock in case a concurrent caller just finished
    if cache_file.exists() {
        if let Ok(cached) = std::fs::read_to_string(&cache_file) {
            if !cached.trim().is_empty() {
                return Ok(cached);
            }
        }
    }

    let ffmpeg = crate::media_engine::find_ffmpeg();
    for fmt in ["srt", "webvtt"] {
        let mut cmd = tokio::process::Command::new(ffmpeg);
        cmd.kill_on_drop(true);
        cmd.args([
            "-v", "error",
            "-nostdin",
            "-y",
            "-i", path,
            "-map", &format!("0:s:{}", idx),
            "-f", fmt,
            "-",
        ]);

        let output_res = tokio::time::timeout(std::time::Duration::from_secs(45), cmd.output()).await;
        if let Ok(Ok(output)) = output_res {
            if output.status.success() && !output.stdout.is_empty() {
                let text = String::from_utf8_lossy(&output.stdout).to_string();
                let _ = std::fs::write(&cache_file, &text);
                prune_subtitle_cache_dir(&cache_dir);
                return Ok(text);
            }
        }
    }

    Err(format!("Could not extract text subtitle stream 0:s:{} from {}", idx, path))
}

#[tauri::command]
pub async fn get_media_subtitles(
    pool: DbState<'_>,
    media_item_id: String,
    file_path: Option<String>,
) -> Result<Vec<crate::models::SubtitleRecordInfo>, String> {
    let mut results = Vec::new();

    // 1. Query external subtitles from the database
    let external_subs: Vec<Subtitle> = sqlx::query_as::<_, Subtitle>("SELECT * FROM subtitles WHERE media_item_id = $1")
        .bind(&media_item_id)
        .fetch_all(&*pool)
        .await
        .unwrap_or_default();

    for sub in external_subs {
        results.push(crate::models::SubtitleRecordInfo {
            id: sub.id.clone(),
            media_item_id: media_item_id.clone(),
            language: sub.language.clone(),
            label: format!("{} (External SRT)", sub.language.to_uppercase()),
            subtitle_type: "external".to_string(),
            file_path: Some(sub.file_path),
            track_index: None,
            is_default: sub.is_default,
        });
    }

    // 2. Discover text-based embedded subtitle tracks in media file (.mkv, .mp4, etc.)
    if let Some(ref path) = file_path {
        if let Ok(info) = crate::media_engine::probe_universal_media(path).await {
            for sub_stream in info.subtitle_streams.iter() {
                if !is_text_subtitle_codec(&sub_stream.codec_name) {
                    continue;
                }
                let lang = if sub_stream.language.is_empty() || sub_stream.language == "und" {
                    format!("Track {}", sub_stream.subtitle_stream_index + 1)
                } else {
                    sub_stream.language.clone()
                };
                let codec = &sub_stream.codec_name;
                let title_suffix = sub_stream.title.as_ref().map(|t| format!(" — {}", t)).unwrap_or_default();
                let forced_tag = if sub_stream.is_forced { " [Forced]" } else { "" };
                results.push(crate::models::SubtitleRecordInfo {
                    id: format!("embedded_{}", sub_stream.subtitle_stream_index),
                    media_item_id: media_item_id.clone(),
                    language: lang.clone(),
                    label: format!("{} — {} (MKV/Embedded{}{})", lang.to_uppercase(), codec.to_uppercase(), title_suffix, forced_tag),
                    subtitle_type: "embedded".to_string(),
                    file_path: Some(path.clone()),
                    track_index: Some(sub_stream.subtitle_stream_index),
                    is_default: if sub_stream.is_default || results.is_empty() { 1 } else { 0 },
                });
            }
        }
    }

    Ok(results)
}

#[tauri::command]
pub async fn read_subtitle_content(
    pool: DbState<'_>,
    file_path: Option<String>,
    subtitle_id: Option<String>,
    track_index: Option<usize>,
) -> Result<String, String> {
    // 1. If subtitle_id is provided and refers to a DB entry
    if let Some(ref sub_id) = subtitle_id {
        if !sub_id.starts_with("embedded_") {
            if let Ok(sub) = sqlx::query_as::<_, Subtitle>("SELECT * FROM subtitles WHERE id = $1")
                .bind(sub_id)
                .fetch_one(&*pool)
                .await
            {
                if std::path::Path::new(&sub.file_path).exists() {
                    return read_subtitle_file_tolerant(std::path::Path::new(&sub.file_path));
                }
            }
        }
    }

    // 2. If file_path is provided — strictly require canonical registration in `subtitles` or `media_files`
    if let Some(ref path) = file_path {
        let canonical = match std::fs::canonicalize(path) {
            Ok(p) if p.is_file() => p,
            _ => return Err("Subtitle source path does not exist or is not a regular file".to_string()),
        };
        let canonical_str = canonical.to_string_lossy().to_string();
        let is_registered: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM subtitles WHERE file_path = $1 OR file_path = $2) \
                  + (SELECT COUNT(*) FROM media_files WHERE file_path = $1 OR file_path = $2)"
        )
        .bind(path)
        .bind(&canonical_str)
        .fetch_one(&*pool)
        .await
        .unwrap_or(0);
        if is_registered == 0 {
            return Err("Access denied: file is not registered in library".to_string());
        }

        let ext = canonical.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext == "srt" || ext == "vtt" || ext == "sub" {
            return read_subtitle_file_tolerant(&canonical);
        }

        // 3. If file is a video container (.mkv, .mp4, etc.) and an embedded track index is requested
        let stream_idx = track_index.or_else(|| {
            subtitle_id.as_ref().and_then(|id| {
                if id.starts_with("embedded_") {
                    id.strip_prefix("embedded_").and_then(|s| s.parse::<usize>().ok())
                } else {
                    None
                }
            })
        });

        if let Some(idx) = stream_idx {
            return extract_embedded_subtitle_cached(&canonical_str, idx).await;
        }
    }

    Err("Subtitle content could not be read or extracted".to_string())
}

#[tauri::command]
pub async fn record_movie_played(
    pool: DbState<'_>,
    media_item_id: String,
    channel_id: Option<String>,
    duration_aired: Option<i32>,
) -> Result<(), String> {
    let ch = channel_id.unwrap_or_else(|| "chan_default".to_string());
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    // Deduplicate atomically inside a transaction (prevents OnAir + TvClient double-counting)
    let recent_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM playback_history \
         WHERE media_item_id = $1 AND channel_id = $2 \
         AND datetime(aired_at) >= datetime('now', '-5 minutes')"
    )
    .bind(&media_item_id)
    .bind(&ch)
    .fetch_one(&mut *tx)
    .await
    .unwrap_or(0);

    if recent_count > 0 {
        return Ok(());
    }

    // 1. Increment play count
    sqlx::query("UPDATE media_items SET play_count = coalesce(play_count, 0) + 1 WHERE id = $1")
        .bind(&media_item_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    // 2. Write playback_history row
    let dur = duration_aired.unwrap_or(0);
    let history_id = format!("ph_{}", uuid::Uuid::new_v4().to_string().replace('-', ""));
    sqlx::query(
        "INSERT OR IGNORE INTO playback_history (id, channel_id, media_item_id, aired_at, duration_aired) \
         VALUES ($1, $2, $3, CURRENT_TIMESTAMP, $4)"
    )
    .bind(&history_id)
    .bind(&ch)
    .bind(&media_item_id)
    .bind(dur)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn import_subtitle(
    window: tauri::WebviewWindow,
    pool: DbState<'_>,
    media_item_id: String,
    language: String,
    subtitle_type: String,
    file_path: String,
) -> Result<String, String> {
    require_main_window(&window)?;
    let canonical = std::fs::canonicalize(&file_path)
        .map_err(|e| format!("Invalid subtitle file path: {}", e))?;
    if !canonical.is_file() {
        return Err("Subtitle path must be a regular file".to_string());
    }
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa" | "sub") {
        return Err("Only .srt, .vtt, .ass, .ssa, or .sub subtitle files can be imported".to_string());
    }
    let meta = std::fs::metadata(&canonical).map_err(|e| e.to_string())?;
    if meta.len() > 5 * 1024 * 1024 {
        return Err("Subtitle file exceeds 5 MB safety limit".to_string());
    }
    let canonical_str = canonical.to_string_lossy().to_string();
    let id = format!("sub_{}", uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO subtitles (id, media_item_id, language, subtitle_type, file_path, is_default) \
         VALUES ($1, $2, $3, $4, $5, $6)"
    )
    .bind(id)
    .bind(media_item_id)
    .bind(language)
    .bind(subtitle_type)
    .bind(canonical_str)
    .bind(1)
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok("Subtitle associated successfully".to_string())
}

#[tauri::command]
pub async fn create_schedule(
    pool: DbState<'_>,
    channel_id: String,
    media_item_id: String,
    start_time_iso: String,
    is_locked: bool,
    explanation: String,
) -> Result<String, String> {
    let start_time = DateTime::parse_from_rfc3339(&start_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    // Fetch media item runtime
    let runtime: i32 = sqlx::query_scalar("SELECT runtime FROM media_items WHERE id = $1")
        .bind(&media_item_id)
        .fetch_one(&*pool)
        .await
        .map_err(|e| e.to_string())?;

    let end_time = start_time + Duration::seconds(runtime as i64);

    // 1. Ensure schedule exists
    let mut schedule_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM schedules WHERE channel_id = $1 AND start_time <= $2 AND end_time >= $3 LIMIT 1"
    )
    .bind(&channel_id)
    .bind(start_time)
    .bind(end_time)
    .fetch_optional(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    if schedule_id.is_none() {
        let new_sched_id = format!("sched_{}", uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO schedules (id, channel_id, name, start_time, end_time) VALUES ($1, $2, $3, $4, $5)"
        )
        .bind(&new_sched_id)
        .bind(&channel_id)
        .bind("Manual Programming Timeline")
        .bind(start_time)
        .bind(end_time + Duration::days(7)) // 1-week horizon default
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
        schedule_id = Some(new_sched_id);
    }

    // 2. Insert schedule entry
    let entry_id = format!("se_{}", uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO schedule_entries (id, schedule_id, media_item_id, start_time, end_time, is_locked, explanation) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)"
    )
    .bind(entry_id)
    .bind(schedule_id.unwrap())
    .bind(media_item_id)
    .bind(start_time)
    .bind(end_time)
    .bind(if is_locked { 1 } else { 0 })
    .bind(explanation)
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok("Program block scheduled successfully".to_string())
}

#[tauri::command]
pub async fn update_schedule(
    pool: DbState<'_>,
    entry_id: String,
    start_time_iso: String,
    end_time_iso: String,
    is_locked: bool,
) -> Result<String, String> {
    let start_time = DateTime::parse_from_rfc3339(&start_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    let end_time = DateTime::parse_from_rfc3339(&end_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    sqlx::query(
        "UPDATE schedule_entries SET start_time = $1, end_time = $2, is_locked = $3 WHERE id = $4"
    )
    .bind(start_time)
    .bind(end_time)
    .bind(if is_locked { 1 } else { 0 })
    .bind(entry_id)
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok("Schedule entry updated".to_string())
}

#[tauri::command]
pub async fn delete_schedule_entry(pool: DbState<'_>, entry_id: String) -> Result<String, String> {
    sqlx::query("DELETE FROM schedule_entries WHERE id = $1")
        .bind(&entry_id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok("Schedule entry deleted successfully".to_string())
}

#[tauri::command]
pub async fn apply_template(
    pool: DbState<'_>,
    channel_id: String,
    template_id: String,
    start_time_iso: String,
) -> Result<String, String> {
    info!("Template apply: channel_id={}, template_id={}, start={}", channel_id, template_id, start_time_iso);

    let day_start = DateTime::parse_from_rfc3339(&start_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    // Fetch template entries ordered by offset
    let entries = sqlx::query(
        "SELECT offset_seconds, duration_seconds, media_type_filter, genre_filter, is_filler \
         FROM template_entries WHERE template_id = $1 ORDER BY offset_seconds ASC"
    )
    .bind(&template_id)
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    if entries.is_empty() {
        return Err("Template has no entries defined".to_string());
    }

    let mut inserted = 0usize;
    for entry in entries {
        let offset_secs: i64 = entry.get::<i64, _>("offset_seconds");
        let duration_secs: i64 = entry.get::<i64, _>("duration_seconds");
        let type_filter: Option<String> = entry.get("media_type_filter");
        let genre_filter: Option<String> = entry.get("genre_filter");
        let is_filler: i64 = entry.get("is_filler");

        let slot_start = day_start + Duration::seconds(offset_secs);
        let slot_end = slot_start + Duration::seconds(duration_secs);

        // Skip if slot is already occupied
        let conflict: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM schedule_entries se \
             JOIN schedules s ON se.schedule_id = s.id \
             WHERE s.channel_id = $1 AND datetime(se.start_time) < datetime($2) AND datetime(se.end_time) > datetime($3)"
        )
        .bind(&channel_id)
        .bind(slot_end.to_rfc3339())
        .bind(slot_start.to_rfc3339())
        .fetch_one(&*pool)
        .await
        .unwrap_or(0);

        if conflict > 0 {
            continue;
        }

        // If filler, skip (bumper insertion is handled by scheduler)
        if is_filler == 1 {
            continue;
        }

        // Pick a matching media_item from the library using bound parameters
        let mut qb: sqlx::QueryBuilder<sqlx::Sqlite> = sqlx::QueryBuilder::new(
            "SELECT mi.id, mf.duration FROM media_items mi \
             JOIN media_files mf ON mf.media_item_id = mi.id \
             WHERE mf.duration > 0"
        );
        if let Some(ref mt) = type_filter {
            if !mt.trim().is_empty() {
                qb.push(" AND mi.media_type = ");
                qb.push_bind(mt.as_str());
            }
        }
        if let Some(ref genre) = genre_filter {
            if !genre.trim().is_empty() {
                qb.push(
                    " AND (mi.id IN (SELECT mg.media_item_id FROM media_genres mg \
                     JOIN genres g ON g.id = mg.genre_id WHERE LOWER(g.name) = LOWER("
                );
                qb.push_bind(genre.as_str());
                qb.push(
                    ")) OR mi.id IN (SELECT mt2.media_item_id FROM media_tags mt2 \
                     JOIN tags tg ON tg.id = mt2.tag_id WHERE LOWER(tg.name) = LOWER("
                );
                qb.push_bind(genre.as_str());
                qb.push(")))");
            }
        }
        qb.push(" ORDER BY coalesce(mi.play_count, 0) ASC, RANDOM() LIMIT 1");

        let picked = qb.build()
            .fetch_optional(&*pool)
            .await
            .map_err(|e| e.to_string())?;

        if let Some(item_row) = picked {
            let media_item_id: String = item_row.get("id");
            let actual_duration: i32 = item_row.get("duration");
            let actual_end = slot_start + Duration::seconds(actual_duration as i64);

            // Ensure a schedule record exists for this channel
            let schedule_id: String = {
                let existing: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM schedules WHERE channel_id = $1 LIMIT 1"
                )
                .bind(&channel_id)
                .fetch_optional(&*pool)
                .await
                .unwrap_or(None);
                if let Some(id) = existing {
                    id
                } else {
                    let new_id = format!("sched_{}", uuid::Uuid::new_v4());
                    sqlx::query(
                        "INSERT INTO schedules (id, channel_id, name, start_time, end_time) VALUES ($1, $2, 'Main Schedule', $3, $4)"
                    )
                    .bind(&new_id)
                    .bind(&channel_id)
                    .bind(slot_start)
                    .bind(slot_start + Duration::days(30))
                    .execute(&*pool)
                    .await
                    .map_err(|e| e.to_string())?;
                    new_id
                }
            };

            let entry_id = format!("se_{}", uuid::Uuid::new_v4());
            sqlx::query(
                "INSERT INTO schedule_entries (id, schedule_id, media_item_id, start_time, end_time, is_locked) \
                 VALUES ($1, $2, $3, $4, $5, 0)"
            )
            .bind(&entry_id)
            .bind(&schedule_id)
            .bind(&media_item_id)
            .bind(slot_start.to_rfc3339())
            .bind(actual_end.to_rfc3339())
            .execute(&*pool)
            .await
            .map_err(|e| e.to_string())?;

            inserted += 1;
        }
    }

    Ok(format!("Template applied: {} entries scheduled", inserted))
}

#[tauri::command]
pub async fn get_current_program(
    pool: DbState<'_>,
    channel_id: String,
    current_time_iso: String,
) -> Result<PlayoutState, String> {
    let current_time = DateTime::parse_from_rfc3339(&current_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    get_playout_state(&pool, &channel_id, current_time)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_next_program(
    pool: DbState<'_>,
    channel_id: String,
    current_time_iso: String,
) -> Result<Option<ScheduleEntryDetails>, String> {
    let current_time = DateTime::parse_from_rfc3339(&current_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    let state = get_playout_state(&pool, &channel_id, current_time)
        .await
        .map_err(|e| e.to_string())?;

    Ok(state.next_entry)
}

#[tauri::command]
pub async fn start_channel(
    pool: DbState<'_>,
    channel_id: String,
    profile_name: String,
    start_time_iso: String,
    end_time_iso: String,
    policy: String,
) -> Result<usize, String> {
    let start_time = DateTime::parse_from_rfc3339(&start_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    let end_time = DateTime::parse_from_rfc3339(&end_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    // Run the rules engine to populate schedule gaps
    generate_auto_schedule(&pool, &channel_id, start_time, end_time, &profile_name, &policy)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_channel_status(pool: DbState<'_>) -> Result<Vec<Channel>, String> {
    // Ensure at least one default channel exists
    let channels: Vec<Channel> = sqlx::query_as::<_, Channel>("SELECT * FROM channels")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?;

    if channels.is_empty() {
        let default_id = "chan_default";
        sqlx::query(
            "INSERT INTO channels (id, name, logo_path, profile_name) VALUES ($1, $2, $3, $4)"
        )
        .bind(default_id)
        .bind("Szklana Skryznka Channel 1")
        .bind("")
        .bind("Mixed Family Channel")
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;

        return Ok(vec![Channel {
            id: default_id.to_string(),
            name: "Szklana Skryznka Channel 1".to_string(),
            logo_path: None,
            profile_name: Some("Mixed Family Channel".to_string()),
            created_at: Utc::now().to_rfc3339(),
            updated_at: Utc::now().to_rfc3339(),
        }]);
    }

    Ok(channels)
}

#[tauri::command]
pub async fn run_diagnostics(pool: DbState<'_>) -> Result<DiagnosticsReport, String> {
    let missing_posters: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_items WHERE poster_path IS NULL OR poster_path = ''"
    )
    .fetch_one(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let missing_backdrops: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_items WHERE backdrop_path IS NULL OR backdrop_path = ''"
    )
    .fetch_one(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let missing_synopsis: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_items WHERE synopsis IS NULL OR synopsis = 'Scanned local content'"
    )
    .fetch_one(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let missing_en: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_items WHERE id NOT IN (SELECT media_item_id FROM subtitles WHERE language = 'en')"
    )
    .fetch_one(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let missing_fr: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_items WHERE id NOT IN (SELECT media_item_id FROM subtitles WHERE language = 'fr')"
    )
    .fetch_one(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    // Duplicate files (by checksum)
    let dup_files: Vec<String> = sqlx::query(
        "SELECT file_path FROM media_files WHERE checksum IN \
         (SELECT checksum FROM media_files GROUP BY checksum HAVING COUNT(*) > 1)"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?
    .into_iter()
    .map(|r| r.get::<String, _>(0))
    .collect();

    // Duplicate titles
    let dup_titles: Vec<String> = sqlx::query(
        "SELECT title FROM media_items GROUP BY title HAVING COUNT(*) > 1"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?
    .into_iter()
    .map(|r| r.get::<String, _>(0))
    .collect();

    Ok(DiagnosticsReport {
        missing_posters_count: missing_posters,
        missing_backdrops_count: missing_backdrops,
        missing_synopsis_count: missing_synopsis,
        missing_english_subs_count: missing_en,
        missing_french_subs_count: missing_fr,
        duplicate_files: dup_files,
        duplicate_metadata: dup_titles,
    })
}

#[tauri::command]
pub async fn select_directory() -> Result<Option<String>, String> {
    let result = rfd::FileDialog::new()
        .pick_folder();
    
    match result {
        Some(path) => Ok(Some(path.to_string_lossy().to_string())),
        None => Ok(None)
    }
}

#[tauri::command]
pub async fn select_subtitle_file() -> Result<Option<String>, String> {
    let file_path = rfd::AsyncFileDialog::new()
        .add_filter("Subtitles", &["srt", "vtt", "ass", "ssa"])
        .pick_file()
        .await;

    match file_path {
        Some(file) => Ok(Some(file.path().to_string_lossy().to_string())),
        None => Ok(None)
    }
}

#[tauri::command]
pub async fn get_watched_paths(pool: DbState<'_>) -> Result<Vec<String>, String> {
    let paths_str: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scanned_paths'")
        .fetch_optional(&*pool)
        .await
        .unwrap_or(None);

    match paths_str {
        Some(s) => {
            let list: Vec<String> = s.split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect();
            Ok(list)
        }
        None => Ok(Vec::new()),
    }
}

#[tauri::command]
pub async fn remove_watched_path(window: tauri::WebviewWindow, pool: DbState<'_>, path: String) -> Result<Vec<String>, String> {
    require_main_window(&window)?;
    let paths_str: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scanned_paths'")
        .fetch_optional(&*pool)
        .await
        .unwrap_or(None);

    let new_list = match paths_str {
        Some(s) => {
            let list: Vec<String> = s.split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty() && p != &path)
                .collect();
            list
        }
        None => Vec::new(),
    };

    let joined = new_list.join(",");
    let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scanned_paths', $1)")
        .bind(&joined)
        .execute(&*pool)
        .await;

    Ok(new_list)
}

#[tauri::command]
pub async fn get_schedule_entries(
    pool: DbState<'_>,
    channel_id: String,
    start_time_iso: String,
    end_time_iso: String,
) -> Result<Vec<ScheduleEntryDetails>, String> {
    let start_time = DateTime::parse_from_rfc3339(&start_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    let end_time = DateTime::parse_from_rfc3339(&end_time_iso)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc);

    // Single JOIN query (eliminates 1+N per-entry lookups)
    let rows = sqlx::query(
        "SELECT se.id, se.schedule_id, se.media_item_id, se.start_time, se.end_time, se.is_locked, se.explanation, \
         mi.title, mi.media_type, mi.runtime, mi.poster_path, mi.backdrop_path, mi.synopsis, mi.year, \
         (SELECT mf.file_path FROM media_files mf WHERE mf.media_item_id = mi.id LIMIT 1) AS file_path, \
         (SELECT mf.audio_tracks FROM media_files mf WHERE mf.media_item_id = mi.id LIMIT 1) AS audio_tracks, \
         (SELECT mf.audio_language FROM media_files mf WHERE mf.media_item_id = mi.id LIMIT 1) AS audio_language, \
         (SELECT mf.embedded_subtitles FROM media_files mf WHERE mf.media_item_id = mi.id LIMIT 1) AS embedded_subtitles, \
         (SELECT d.name FROM directors d JOIN media_directors md ON d.id = md.director_id WHERE md.media_item_id = mi.id LIMIT 1) AS director \
         FROM schedule_entries se \
         JOIN schedules s ON se.schedule_id = s.id \
         JOIN media_items mi ON mi.id = se.media_item_id \
         WHERE s.channel_id = $1 AND datetime(se.end_time) >= datetime($2) AND datetime(se.start_time) <= datetime($3) \
         ORDER BY datetime(se.start_time) ASC"
    )
    .bind(&channel_id)
    .bind(start_time)
    .bind(end_time)
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let details = rows
        .into_iter()
        .map(|row| {
            let entry = crate::models::ScheduleEntry {
                id: row.get("id"),
                schedule_id: row.get("schedule_id"),
                media_item_id: row.get("media_item_id"),
                start_time: row.get("start_time"),
                end_time: row.get("end_time"),
                is_locked: row.get("is_locked"),
                explanation: row.get("explanation"),
            };
            ScheduleEntryDetails {
                entry,
                item_title: row.get("title"),
                media_type: row.get("media_type"),
                duration: row.get("runtime"),
                poster_path: row.get("poster_path"),
                backdrop_path: row.get("backdrop_path"),
                file_path: row.get("file_path"),
                audio_tracks: row.get("audio_tracks"),
                audio_language: row.get("audio_language"),
                embedded_subtitles: row.get("embedded_subtitles"),
                synopsis: row.get("synopsis"),
                year: row.get("year"),
                director: row.get("director"),
            }
        })
        .collect();

    Ok(details)
}

#[tauri::command]
pub async fn get_setting(window: tauri::WebviewWindow, pool: DbState<'_>, key: String) -> Result<Option<String>, String> {
    if crate::secrets::is_secret_key(&key) {
        require_main_window(&window)?;
        return Ok(crate::secrets::get_secret(&pool, &key).await);
    }
    let value: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(value)
}

#[tauri::command]
pub async fn set_setting(window: tauri::WebviewWindow, pool: DbState<'_>, key: String, value: String) -> Result<String, String> {
    require_main_window(&window)?;
    if crate::secrets::is_secret_key(&key) {
        crate::secrets::set_secret(&pool, &key, &value).await?;
        return Ok("Secret setting saved securely".to_string());
    }
    sqlx::query("INSERT INTO settings (key, value) VALUES ($1, $2) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(&key)
        .bind(&value)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    update_subtitle_style_cache(&key, &value);
    Ok("Setting saved successfully".to_string())
}

#[tauri::command]
pub async fn test_api_key(provider: String, api_key: String) -> Result<String, String> {
    let key = api_key.trim();
    let client = reqwest::Client::builder()
        .user_agent(concat!("SzklanaSkryznka v", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    match provider.as_str() {
        "tmdb" => {
            if key.is_empty() {
                return Err("TMDb API key is empty".to_string());
            }
            let is_v4 = key.len() > 45;
            let req = if is_v4 {
                client
                    .get("https://api.themoviedb.org/3/configuration")
                    .header("Authorization", format!("Bearer {}", key))
            } else {
                client
                    .get("https://api.themoviedb.org/3/configuration")
                    .query(&[("api_key", key)])
            };
            let res = req.send().await.map_err(|e| format!("Network error: {}", e.without_url()))?;
            if res.status().is_success() {
                Ok(if is_v4 {
                    "TMDb connected (v4 Read Access Token)".to_string()
                } else {
                    "TMDb connected (v3 API Key)".to_string()
                })
            } else {
                Err(format!("TMDb rejected key (HTTP {})", res.status().as_u16()))
            }
        }
        "omdb" => {
            if key.is_empty() {
                return Err("OMDb API key is empty".to_string());
            }
            let res = client
                .get("https://www.omdbapi.com/")
                .query(&[("apikey", key), ("i", "tt0111161")])
                .send()
                .await
                .map_err(|e| format!("Network error: {}", e.without_url()))?;
            let status = res.status();
            let body: serde_json::Value = res.json().await.unwrap_or_default();
            if status.is_success() && body["Response"].as_str() == Some("True") {
                Ok("OMDb API key valid".to_string())
            } else {
                let msg = body["Error"]
                    .as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
                Err(format!("OMDb failed: {}", msg))
            }
        }
        "anilist" => {
            let (query, use_auth) = if key.is_empty() {
                ("{ Media(id: 1, type: ANIME) { id } }", false)
            } else {
                ("{ Viewer { name } }", true)
            };
            let mut req = client
                .post("https://graphql.anilist.co")
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .json(&serde_json::json!({ "query": query }));
            if use_auth {
                req = req.header("Authorization", format!("Bearer {}", key));
            }
            let res = req.send().await.map_err(|e| format!("Network error: {}", e.without_url()))?;
            let status = res.status();
            let body: serde_json::Value = res.json().await.unwrap_or_default();
            if !status.is_success() || body.get("errors").is_some() {
                let err_msg = body["errors"][0]["message"]
                    .as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
                return Err(format!("AniList failed: {}", err_msg));
            }
            if use_auth {
                if let Some(name) = body["data"]["Viewer"]["name"].as_str() {
                    Ok(format!("AniList authenticated as {}", name))
                } else {
                    Err("AniList token invalid (no viewer returned)".to_string())
                }
            } else {
                Ok("AniList public API reachable (no key required)".to_string())
            }
        }
        "opensubtitles" => {
            if key.is_empty() {
                return Err("OpenSubtitles API key is empty".to_string());
            }
            let res = client
                .get("https://api.opensubtitles.com/api/v1/subtitles")
                .query(&[("query", "matrix"), ("languages", "en")])
                .header("Api-Key", key)
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| format!("Network error: {}", e))?;
            if res.status().is_success() {
                Ok("OpenSubtitles API key valid".to_string())
            } else {
                Err(format!(
                    "OpenSubtitles rejected key (HTTP {})",
                    res.status().as_u16()
                ))
            }
        }
        _ => Err(format!("Unknown API provider: {}", provider)),
    }
}

#[tauri::command]
pub async fn purge_database(window: tauri::WebviewWindow, app: tauri::AppHandle, pool: DbState<'_>, target: String) -> Result<String, String> {
    require_main_window(&window)?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let result = match target.as_str() {
        "library" => {
            sqlx::query("DELETE FROM media_genres").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_actors").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_directors").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_tags").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM subtitles").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_files").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_items").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            Ok("Library assets successfully purged.".to_string())
        }
        "schedule" => {
            sqlx::query("DELETE FROM schedule_entries").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM schedules").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            Ok("Scheduled blocks successfully purged.".to_string())
        }
        "all_keep_settings" => {
            sqlx::query("DELETE FROM media_genres").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_actors").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_directors").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_tags").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM subtitles").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_files").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_items").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM schedule_entries").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM schedules").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM playback_history").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM watchlists").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM suggestion_watchlists").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM analysis_jobs").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            Ok("Library and schedule records successfully purged.".to_string())
        }
        "all" => {
            sqlx::query("DELETE FROM media_genres").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_actors").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_directors").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_tags").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM subtitles").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_files").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM media_items").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM schedule_entries").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM schedules").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM playback_history").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM watchlists").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM suggestion_watchlists").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM analysis_jobs").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM settings").execute(&mut *tx).await.map_err(|e| e.to_string())?;
            Ok("Complete database & watched folder paths successfully purged.".to_string())
        }
        _ => Err("Invalid purge target".to_string())
    };

    if result.is_ok() {
        tx.commit().await.map_err(|e| e.to_string())?;
        let _ = app.emit("library-updated", ());
        let _ = app.emit("database-purged", &target);
    }
    result
}

#[tauri::command]
pub async fn get_smart_suggestions(
    pool: DbState<'_>,
    min_rating: Option<f64>,
) -> Result<Vec<serde_json::Value>, String> {
    let rating_threshold = min_rating.unwrap_or(7.5);

    // ── Step 1: Derive top 3 genres from the user's most-played library content ──
    let top_genres: Vec<String> = sqlx::query_scalar(
        "SELECT g.name FROM genres g \
         JOIN media_genres mg ON mg.genre_id = g.id \
         JOIN media_items mi ON mi.id = mg.media_item_id \
         WHERE coalesce(mi.play_count, 0) > 0 \
         GROUP BY g.id ORDER BY SUM(mi.play_count) DESC LIMIT 3"
    )
    .fetch_all(&*pool)
    .await
    .unwrap_or_default();

    let use_affinity = !top_genres.is_empty();

    // ── Step 2: Query all_movies, boosting affinity genres using bound parameters ──
    let rows = if use_affinity {
        let mut qb: sqlx::QueryBuilder<sqlx::Sqlite> = sqlx::QueryBuilder::new(
            "SELECT id, title, year, director, cast_actors, synopsis, rating, poster_path, CASE WHEN ("
        );
        for (i, g) in top_genres.iter().enumerate() {
            if i > 0 {
                qb.push(" OR ");
            }
            let pattern = format!("%{}%", g.to_lowercase());
            qb.push("(LOWER(synopsis) LIKE ");
            qb.push_bind(pattern.clone());
            qb.push(" OR LOWER(title) LIKE ");
            qb.push_bind(pattern);
            qb.push(")");
        }
        qb.push(
            ") THEN 1 ELSE 0 END AS affinity_hit \
             FROM all_movies \
             WHERE title NOT IN (SELECT title FROM media_items) \
             AND rating >= "
        );
        qb.push_bind(rating_threshold);
        qb.push(" ORDER BY affinity_hit DESC, rating DESC, RANDOM() LIMIT 20");
        qb.build().fetch_all(&*pool).await.map_err(|e| e.to_string())?
    } else {
        sqlx::query(
            "SELECT id, title, year, director, cast_actors, synopsis, rating, poster_path, 0 AS affinity_hit \
             FROM all_movies \
             WHERE title NOT IN (SELECT title FROM media_items) \
             AND rating >= $1 \
             ORDER BY RANDOM() LIMIT 20"
        )
        .bind(rating_threshold)
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?
    };

    // Take up to 10, prefer affinity hits first (already sorted)
    let mut results = Vec::new();
    for row in rows.into_iter().take(10) {
        let id: String = row.get("id");
        let title: String = row.get("title");
        let year: i32 = row.get("year");
        let director: String = row.get("director");
        let cast_actors: String = row.get("cast_actors");
        let synopsis: String = row.get("synopsis");
        let rating: f64 = row.get("rating");
        let poster_path: Option<String> = row.get("poster_path");
        let affinity_hit: i32 = row.get("affinity_hit");

        let source_engine = if use_affinity && affinity_hit == 1 {
            format!("Genre Affinity ({})", top_genres.join(", "))
        } else if use_affinity {
            "Library Match".to_string()
        } else {
            "Curated Discovery".to_string()
        };

        results.push(serde_json::json!({
            "id": id,
            "title": title,
            "year": year,
            "director": director,
            "cast": cast_actors.split(", ").map(|s| s.to_string()).collect::<Vec<String>>(),
            "synopsis": synopsis,
            "rating": rating,
            "poster_path": poster_path,
            "sourceEngine": source_engine,
            "affinityHit": affinity_hit == 1,
        }));
    }

    Ok(results)
}

#[tauri::command]
pub async fn refresh_item_metadata(app: tauri::AppHandle, pool: DbState<'_>, item_id: String, search_override: Option<String>) -> Result<String, String> {
    // 1. Fetch item title, year, and media_type from database
    let item: crate::models::MediaItem = sqlx::query_as::<_, crate::models::MediaItem>(
        "SELECT * FROM media_items WHERE id = $1"
    )
    .bind(&item_id)
    .fetch_one(&*pool)
    .await
    .map_err(|e| format!("Failed to find media item: {}", e))?;

    // 2. Fetch TMDb and OMDb API Keys (OS Keychain with SQLite fallback)
    let api_key = crate::secrets::get_secret(&pool, "tmdb_api_key").await;
    let omdb_key = crate::secrets::get_secret(&pool, "omdb_api_key").await;

    // 3. Fetch online metadata
    let query_title = match &search_override {
        Some(over) if !over.trim().is_empty() => over.trim().to_string(),
        _ => item.title.clone(),
    };
    let query_year = if search_override.is_some() { None } else { item.year };
    let mut online = crate::scanner::fetch_online_metadata(&query_title, query_year, &item.media_type, api_key.clone(), omdb_key.clone()).await;

    // Fallback logic from scanner
    if online.poster_path.is_none() && item.media_type == "Movie" {
        if let Ok(Some(ref_row)) = sqlx::query(
            "SELECT synopsis, rating, poster_path, director, cast_actors FROM all_movies WHERE title = $1 LIMIT 1"
        )
        .bind(&item.title)
        .fetch_optional(&*pool)
        .await {
            let synopsis: String = ref_row.get("synopsis");
            let rating: f64 = ref_row.get("rating");
            let poster_path: Option<String> = ref_row.get("poster_path");
            let director: String = ref_row.get("director");
            let cast_actors: String = ref_row.get("cast_actors");

            online.synopsis = synopsis;
            online.rating = rating;
            online.poster_path = poster_path;
            if !director.is_empty() {
                online.directors = vec![director];
            }
            if !cast_actors.is_empty() {
                online.cast = cast_actors.split(", ").map(|s| s.to_string()).collect();
            }
        }
    }

    // 4. Update MediaItem in database
    let local_poster_path = if let Some(ref path_str) = online.poster_path {
        crate::scanner::download_poster_locally(&app, path_str).await
    } else {
        None
    };
    let final_poster = local_poster_path.clone().or(online.poster_path.clone());

    if let Some(online_rt) = online.runtime {
        sqlx::query(
            "UPDATE media_items SET original_title = $1, synopsis = $2, rating = $3, poster_path = $4, backdrop_path = $5, runtime = $6, updated_at = $7, rt_score = $8, imdb_score = $9 \
             WHERE id = $10"
        )
        .bind(&item.title)
        .bind(&online.synopsis)
        .bind(online.rating)
        .bind(&final_poster)
        .bind(&online.backdrop_path)
        .bind(online_rt)
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(&online.rt_score)
        .bind(&online.imdb_score)
        .bind(&item_id)
        .execute(&*pool)
        .await
        .map_err(|e| format!("Failed to update media item: {}", e))?;
    } else {
        sqlx::query(
            "UPDATE media_items SET original_title = $1, synopsis = $2, rating = $3, poster_path = $4, backdrop_path = $5, updated_at = $6, rt_score = $7, imdb_score = $8 \
             WHERE id = $9"
        )
        .bind(&item.title)
        .bind(&online.synopsis)
        .bind(online.rating)
        .bind(&final_poster)
        .bind(&online.backdrop_path)
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(&online.rt_score)
        .bind(&online.imdb_score)
        .bind(&item_id)
        .execute(&*pool)
        .await
        .map_err(|e| format!("Failed to update media item: {}", e))?;
    }

    // 5. Refresh genres
    sqlx::query("DELETE FROM media_genres WHERE media_item_id = $1").bind(&item_id).execute(&*pool).await.map_err(|e| e.to_string())?;
    for genre_name in &online.genres {
        let mut genre_id: Option<String> = sqlx::query_scalar("SELECT id FROM genres WHERE name = $1").bind(genre_name).fetch_optional(&*pool).await.map_err(|e| e.to_string())?;
        if genre_id.is_none() {
            let new_id = format!("gen_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO genres (id, name) VALUES ($1, $2)").bind(&new_id).bind(genre_name).execute(&*pool).await.map_err(|e| e.to_string())?;
            genre_id = Some(new_id);
        }
        sqlx::query("INSERT INTO media_genres (media_item_id, genre_id) VALUES ($1, $2)").bind(&item_id).bind(genre_id.unwrap()).execute(&*pool).await.map_err(|e| e.to_string())?;
    }

    // 6. Refresh directors
    sqlx::query("DELETE FROM media_directors WHERE media_item_id = $1").bind(&item_id).execute(&*pool).await.map_err(|e| e.to_string())?;
    for dir_name in &online.directors {
        let mut dir_id: Option<String> = sqlx::query_scalar("SELECT id FROM directors WHERE name = $1").bind(dir_name).fetch_optional(&*pool).await.map_err(|e| e.to_string())?;
        if dir_id.is_none() {
            let new_id = format!("dir_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO directors (id, name) VALUES ($1, $2)").bind(&new_id).bind(dir_name).execute(&*pool).await.map_err(|e| e.to_string())?;
            dir_id = Some(new_id);
        }
        sqlx::query("INSERT INTO media_directors (media_item_id, director_id) VALUES ($1, $2)").bind(&item_id).bind(dir_id.unwrap()).execute(&*pool).await.map_err(|e| e.to_string())?;
    }

    // 7. Refresh cast actors
    sqlx::query("DELETE FROM media_actors WHERE media_item_id = $1").bind(&item_id).execute(&*pool).await.map_err(|e| e.to_string())?;
    for act_name in &online.cast {
        let mut act_id: Option<String> = sqlx::query_scalar("SELECT id FROM actors WHERE name = $1").bind(act_name).fetch_optional(&*pool).await.map_err(|e| e.to_string())?;
        if act_id.is_none() {
            let new_id = format!("act_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO actors (id, name) VALUES ($1, $2)").bind(&new_id).bind(act_name).execute(&*pool).await.map_err(|e| e.to_string())?;
            act_id = Some(new_id);
        }
        sqlx::query("INSERT INTO media_actors (media_item_id, actor_id) VALUES ($1, $2)").bind(&item_id).bind(act_id.unwrap()).execute(&*pool).await.map_err(|e| e.to_string())?;
    }

    // 8. Refresh Automated Tags: "Documentary", "TV show", "Late Night", "Movie"
    sqlx::query("DELETE FROM media_tags WHERE media_item_id = $1")
        .bind(&item_id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    
    let duration: i32 = sqlx::query_scalar("SELECT duration FROM media_files WHERE media_item_id = $1")
        .bind(&item_id)
        .fetch_optional(&*pool)
        .await
        .unwrap_or(None)
        .unwrap_or(0);

    let mut auto_tags = Vec::new();
    if item.media_type == "Movie" && !(duration > 0 && duration < 1800) {
        auto_tags.push("Movie".to_string());
    }
    if item.media_type == "Episode" || item.media_type == "TVShow" || item.media_type == "Anime" {
        auto_tags.push("TV show".to_string());
    }
    if item.media_type == "Documentary" || online.genres.iter().any(|g| g.to_lowercase().contains("documentary")) {
        auto_tags.push("Documentary".to_string());
    }
    if duration > 0 && duration < 1800 {
        auto_tags.push("Shorts".to_string());
    }
    if online.directors.iter().any(|d| d.to_lowercase().contains("walt disney")) || online.genres.iter().any(|g| g.to_lowercase().contains("animation")) {
        auto_tags.push("Animation".to_string());
    }


    for tag_name in &auto_tags {
        let mut tag_id: Option<String> = sqlx::query_scalar("SELECT id FROM tags WHERE name = $1")
            .bind(tag_name)
            .fetch_optional(&*pool)
            .await
            .map_err(|e| e.to_string())?;

        if tag_id.is_none() {
            let new_id = format!("tag_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO tags (id, name) VALUES ($1, $2)")
                .bind(&new_id)
                .bind(tag_name)
                .execute(&*pool)
                .await
                .map_err(|e| e.to_string())?;
            tag_id = Some(new_id);
        }

        sqlx::query("INSERT INTO media_tags (media_item_id, tag_id) VALUES ($1, $2)")
            .bind(&item_id)
            .bind(tag_id.unwrap())
            .execute(&*pool)
            .await
            .map_err(|e| e.to_string())?;
    }

    // Run automated tag cleaning rules (Shorts / Movie / Animation duration validations)
    let _ = crate::scanner::check_and_clean_tags(&pool, &item_id).await;

    Ok("Metadata successfully refreshed from online API".to_string())
}

#[tauri::command]
pub async fn open_app_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub async fn get_player_url() -> Result<String, String> {
    Ok("http://127.0.0.1:8098/player".to_string())
}

#[tauri::command]
pub async fn quit_app(window: tauri::WebviewWindow, app: tauri::AppHandle, state: State<'_, TranscoderState>) -> Result<(), String> {
    require_main_window(&window)?;
    let mut lock = state.process.lock().await;
    if let Some(mut child) = lock.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn select_custom_poster(app: tauri::AppHandle) -> Result<Option<String>, String> {
    // 1. Show file picker
    let file_path = rfd::AsyncFileDialog::new()
        .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
        .pick_file()
        .await;

    if let Some(file) = file_path {
        let original_path = file.path();
        
        // 2. Prepare posters directory in app data dir
        let app_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
        let posters_dir = app_dir.join("posters");
        if !posters_dir.exists() {
            std::fs::create_dir_all(&posters_dir).map_err(|e| e.to_string())?;
        }

        // 3. Generate a unique name for the poster
        let extension = original_path.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
        let unique_name = format!("{}.{}", uuid::Uuid::new_v4(), extension);
        let destination_path = posters_dir.join(&unique_name);

        // 4. Copy the file
        std::fs::copy(original_path, &destination_path).map_err(|e| e.to_string())?;

        // 5. Return the absolute path as String
        return Ok(Some(destination_path.to_string_lossy().to_string()));
    }

    Ok(None)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenSubtitlesResult {
    pub id: String,
    pub language: String,
    pub release: String,
    pub download_count: i32,
    pub votes: Option<i32>,
    pub file_id: u32,
    pub file_name: String,
    pub moviehash_match: bool,
    pub from_trusted: bool,
    pub hearing_impaired: bool,
    pub score: i32,
    pub is_best: bool,
}

/// Computes the official 64-bit OpenSubtitles `moviehash` (file_size + wrapping sum of
/// first 64 KB and last 64 KB as little-endian u64s). Reads only 128 KB (< 1 ms).
pub fn compute_opensubtitles_hash(file_path: &str) -> Option<(String, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    const CHUNK: usize = 65_536;
    let mut file = std::fs::File::open(file_path).ok()?;
    let size = file.metadata().ok()?.len();
    if size < CHUNK as u64 {
        return None;
    }

    let mut hash: u64 = size;
    let mut buf = vec![0u8; CHUNK];

    file.read_exact(&mut buf).ok()?;
    for chunk in buf.as_chunks::<8>().0 {
        hash = hash.wrapping_add(u64::from_le_bytes(*chunk));
    }

    file.seek(SeekFrom::End(-(CHUNK as i64))).ok()?;
    file.read_exact(&mut buf).ok()?;
    for chunk in buf.as_chunks::<8>().0 {
        hash = hash.wrapping_add(u64::from_le_bytes(*chunk));
    }

    Some((format!("{:016x}", hash), size))
}

#[allow(clippy::too_many_arguments)]
fn score_subtitle_candidate(
    local_filename_lower: &str,
    release: &str,
    moviehash_match: bool,
    from_trusted: bool,
    hearing_impaired: bool,
    ai_translated: bool,
    machine_translated: bool,
    download_count: i32,
    votes: Option<i32>,
) -> i32 {
    let mut score: i32 = 0;

    if moviehash_match {
        score += 100;
    }

    let rel_lower = release.to_lowercase();
    let source_tokens = [
        "bluray", "blu-ray", "bdrip", "brrip", "remux",
        "web-dl", "webdl", "webrip", "hdrip", "hdtv", "dvdrip",
        "2160p", "1080p", "720p",
    ];
    let mut source_matches = 0;
    for tok in source_tokens {
        if local_filename_lower.contains(tok) && rel_lower.contains(tok) {
            source_matches += 1;
        }
    }
    score += (source_matches * 15).min(30);

    if let Some(group) = local_filename_lower.rsplit('-').next() {
        let g = group.split('.').next().unwrap_or("").trim();
        if g.len() >= 3 && g.len() <= 16 && rel_lower.contains(g) {
            score += 20;
        }
    }

    if from_trusted {
        score += 20;
    }
    if !hearing_impaired {
        score += 15;
    }
    if ai_translated || machine_translated {
        score -= 25;
    }

    let dl_bonus = ((download_count.max(0) as f64 + 1.0).log10() * 3.5).round() as i32;
    score += dl_bonus.min(12);
    if let Some(v) = votes {
        if v > 0 {
            score += (v / 2).min(3);
        }
    }

    score
}

pub async fn search_opensubtitles_internal(
    pool: &SqlitePool,
    item_id: &str,
    languages: &str,
) -> Result<Vec<OpenSubtitlesResult>, String> {
    let item: crate::models::MediaItem = sqlx::query_as::<_, crate::models::MediaItem>(
        "SELECT * FROM media_items WHERE id = $1"
    )
    .bind(item_id)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Database error: {}", e))?;

    let video_path: Option<String> = sqlx::query_scalar(
        "SELECT file_path FROM media_files WHERE media_item_id = $1 LIMIT 1"
    )
    .bind(item_id)
    .fetch_optional(pool)
    .await
    .unwrap_or(None);

    let local_filename_lower = video_path
        .as_deref()
        .and_then(|p| std::path::Path::new(p).file_stem())
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let hash_info = video_path.as_deref().and_then(compute_opensubtitles_hash);

    let api_key = crate::secrets::get_secret(pool, "opensubtitles_api_key").await;
    let key_val = api_key.unwrap_or_default().trim().to_string();

    if key_val.is_empty() {
        let clean_title = item.title.replace([':', '.'], " ");
        let mut mocks = vec![
            OpenSubtitlesResult {
                id: "mock_sub_fr".to_string(),
                language: "fr".to_string(),
                release: format!("{}.1080p.BluRay.x264", clean_title.replace(' ', ".")),
                download_count: 850,
                votes: Some(5),
                file_id: 10004,
                file_name: format!("{}.fr.srt", item.title),
                moviehash_match: true,
                from_trusted: true,
                hearing_impaired: false,
                score: 145,
                is_best: true,
            },
            OpenSubtitlesResult {
                id: "mock_sub_1".to_string(),
                language: "en".to_string(),
                release: format!("{}.1080p.BluRay.x264", clean_title.replace(' ', ".")),
                download_count: 1250,
                votes: Some(5),
                file_id: 10001,
                file_name: format!("{}.en.srt", item.title),
                moviehash_match: true,
                from_trusted: true,
                hearing_impaired: false,
                score: 147,
                is_best: true,
            },
        ];
        if !languages.is_empty() {
            let allowed: Vec<&str> = languages.split(',').map(|s| s.trim()).collect();
            mocks.retain(|m| allowed.contains(&m.language.as_str()));
        }
        return Ok(mocks);
    }

    let client = reqwest::Client::builder()
        .user_agent("SzklanaSkryznka v1.0.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut params: Vec<String> = Vec::new();
    params.push(format!("languages={}", languages));
    if let Some((ref mhash, _)) = hash_info {
        params.push(format!("moviehash={}", mhash));
    }
    if let Some(ref raw_imdb) = item.imdb_id {
        let digits = raw_imdb.trim().trim_start_matches("tt");
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            params.push(format!("imdb_id={}", digits));
        }
    }
    params.push(format!("query={}", crate::scanner::urlencode(&item.title)));
    if let Some(y) = item.year {
        params.push(format!("year={}", y));
    }

    let search_url = format!("https://api.opensubtitles.com/api/v1/subtitles?{}", params.join("&"));
    let response = client
        .get(&search_url)
        .header("Api-Key", &key_val)
        .header("Content-Type", "application/json")
        .send()
        .await
        .map_err(|e| format!("OpenSubtitles search request failed: {}", e))?;

    let status_u16 = response.status().as_u16();
    if status_u16 == 429 || status_u16 == 406 {
        return Err("QUOTA_EXCEEDED".to_string());
    }
    if !response.status().is_success() {
        return Err(format!("OpenSubtitles API error status: {}", response.status()));
    }

    let json_body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse OpenSubtitles search response JSON: {}", e))?;

    let mut results = Vec::new();
    if let Some(data_arr) = json_body["data"].as_array() {
        for sub_item in data_arr {
            let id = sub_item["id"].as_str().unwrap_or("").to_string();
            let attributes = &sub_item["attributes"];
            let language = attributes["language"].as_str().unwrap_or("en").to_lowercase();
            let release = attributes["release"].as_str().unwrap_or("unknown").to_string();
            let download_count = attributes["download_count"].as_i64().unwrap_or(0) as i32;
            let votes = attributes["votes"].as_i64().map(|v| v as i32);
            let moviehash_match = attributes["moviehash_match"].as_bool().unwrap_or(false);
            let from_trusted = attributes["from_trusted"].as_bool().unwrap_or(false);
            let hearing_impaired = attributes["hearing_impaired"].as_bool().unwrap_or(false);
            let ai_translated = attributes["ai_translated"].as_bool().unwrap_or(false);
            let machine_translated = attributes["machine_translated"].as_bool().unwrap_or(false);

            let score = score_subtitle_candidate(
                &local_filename_lower,
                &release,
                moviehash_match,
                from_trusted,
                hearing_impaired,
                ai_translated,
                machine_translated,
                download_count,
                votes,
            );

            if let Some(files_arr) = attributes["files"].as_array() {
                for file_obj in files_arr {
                    let file_id = file_obj["file_id"].as_u64().unwrap_or(0) as u32;
                    let file_name = file_obj["file_name"].as_str().unwrap_or("subtitle.srt").to_string();
                    if file_id == 0 {
                        continue;
                    }
                    results.push(OpenSubtitlesResult {
                        id: id.clone(),
                        language: language.clone(),
                        release: release.clone(),
                        download_count,
                        votes,
                        file_id,
                        file_name,
                        moviehash_match,
                        from_trusted,
                        hearing_impaired,
                        score,
                        is_best: false,
                    });
                }
            }
        }
    }

    results.sort_by(|a, b| {
        let lang_rank = |l: &str| match l {
            "fr" => 0,
            "en" => 1,
            _ => 2,
        };
        lang_rank(&a.language)
            .cmp(&lang_rank(&b.language))
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| b.download_count.cmp(&a.download_count))
    });

    let mut seen_langs = std::collections::HashSet::new();
    for res in &mut results {
        if seen_langs.insert(res.language.clone()) {
            res.is_best = true;
        }
    }

    Ok(results)
}

#[tauri::command]
pub async fn search_opensubtitles(pool: DbState<'_>, item_id: String) -> Result<Vec<OpenSubtitlesResult>, String> {
    search_opensubtitles_internal(&pool, &item_id, "en,fr").await
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadBody {
    pub file_id: u32,
}

pub async fn download_opensubtitles_internal(
    pool: &SqlitePool,
    media_item_id: &str,
    file_id: u32,
    language: &str,
) -> Result<String, String> {
    let video_path: Option<String> = sqlx::query_scalar(
        "SELECT file_path FROM media_files WHERE media_item_id = $1 LIMIT 1"
    )
    .bind(media_item_id)
    .fetch_optional(pool)
    .await
    .unwrap_or(None);

    let video_path_str = video_path.ok_or_else(|| "No video file found for this media item.".to_string())?;
    let path = std::path::Path::new(&video_path_str);
    let parent_dir = path.parent().ok_or_else(|| "Failed to get video file directory.".to_string())?;
    let stem = path.file_stem().ok_or_else(|| "Failed to parse video filename.".to_string())?.to_string_lossy();

    let lang_lower = language.trim().to_lowercase();
    let valid_lang = !lang_lower.is_empty()
        && lang_lower.len() <= 10
        && lang_lower.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        && !lang_lower.starts_with('-')
        && !lang_lower.ends_with('-');
    if !valid_lang {
        return Err(format!("Invalid subtitle language code: {}", language));
    }
    let subtitle_filename = format!("{}.{}.srt", stem, lang_lower);
    let subtitle_file_path = parent_dir.join(&subtitle_filename);
    let subtitle_path_str = subtitle_file_path.to_string_lossy().to_string();

    let api_key = crate::secrets::get_secret(pool, "opensubtitles_api_key").await;
    let key_val = api_key.unwrap_or_default().trim().to_string();

    if key_val.is_empty() {
        let mock_srt_content = "1\n00:00:01,000 --> 00:00:10,000\n[Szklana Skrzynka] Subtitle downloaded successfully from OpenSubtitles!\n\n2\n00:00:15,000 --> 00:00:25,000\nEnjoy watching your movie!\n";
        std::fs::write(&subtitle_file_path, mock_srt_content)
            .map_err(|e| format!("Failed to write mock subtitle file: {}", e))?;
    } else {
        let client = reqwest::Client::builder()
            .user_agent("SzklanaSkryznka v1.0.0")
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let download_url = "https://api.opensubtitles.com/api/v1/download";
        let body = DownloadBody { file_id };

        let response = client
            .post(download_url)
            .header("Api-Key", &key_val)
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("OpenSubtitles download request failed: {}", e))?;

        let status_u16 = response.status().as_u16();
        if status_u16 == 406 || status_u16 == 429 {
            return Err("QUOTA_EXCEEDED".to_string());
        }
        if !response.status().is_success() {
            return Err(format!("OpenSubtitles download API error status: {}", response.status()));
        }

        let json_res: serde_json::Value = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse OpenSubtitles download response: {}", e))?;

        let download_link = json_res["link"]
            .as_str()
            .ok_or_else(|| "No download link returned from OpenSubtitles API.".to_string())?;

        if !download_link.starts_with("https://") {
            return Err("Rejected non-HTTPS subtitle download URL".to_string());
        }

        let srt_res = client
            .get(download_link)
            .send()
            .await
            .map_err(|e| format!("Failed to fetch srt file link: {}", e.without_url()))?;

        if !srt_res.status().is_success() {
            return Err(format!("Subtitle download returned HTTP {}", srt_res.status()));
        }
        if let Some(len) = srt_res.content_length() {
            if len > 5 * 1024 * 1024 {
                return Err("Subtitle download exceeds 5 MB safety limit".to_string());
            }
        }

        let srt_bytes = srt_res
            .bytes()
            .await
            .map_err(|e| format!("Failed to read srt bytes: {}", e.without_url()))?;
        if srt_bytes.len() > 5 * 1024 * 1024 {
            return Err("Subtitle payload exceeds 5 MB safety limit".to_string());
        }

        std::fs::write(&subtitle_file_path, srt_bytes)
            .map_err(|e| format!("Failed to save srt file: {}", e))?;
    }

    let exists: Option<String> = sqlx::query_scalar(
        "SELECT id FROM subtitles WHERE media_item_id = $1 AND file_path = $2 LIMIT 1"
    )
    .bind(media_item_id)
    .bind(&subtitle_path_str)
    .fetch_optional(pool)
    .await
    .unwrap_or(None);

    if exists.is_none() {
        let sub_id = format!("sub_{}", uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO subtitles (id, media_item_id, language, subtitle_type, file_path, is_default) \
             VALUES ($1, $2, $3, $4, $5, 0)"
        )
        .bind(&sub_id)
        .bind(media_item_id)
        .bind(&lang_lower)
        .bind("External (.srt)")
        .bind(&subtitle_path_str)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to insert subtitle record in database: {}", e))?;
    }

    Ok(subtitle_path_str)
}

#[tauri::command]
pub async fn download_opensubtitles(
    pool: DbState<'_>,
    media_item_id: String,
    file_id: u32,
    language: String,
) -> Result<String, String> {
    download_opensubtitles_internal(&pool, &media_item_id, file_id, &language).await
}

/// Automatically searches OpenSubtitles using `moviehash` + release scoring and downloads
/// the single highest-scoring subtitle for the requested language (e.g. `"en"` or `"fr"`).
#[tauri::command]
pub async fn auto_download_best_subtitle(
    pool: DbState<'_>,
    media_item_id: String,
    language: String,
) -> Result<String, String> {
    let lang = language.trim().to_lowercase();
    let results = search_opensubtitles_internal(&pool, &media_item_id, &lang).await?;
    let best = results
        .into_iter()
        .find(|r| r.language == lang)
        .ok_or_else(|| format!("No {} subtitles found on OpenSubtitles for this title.", lang.to_uppercase()))?;

    let saved_path = download_opensubtitles_internal(&pool, &media_item_id, best.file_id, &best.language).await?;
    let match_tag = if best.moviehash_match { "Hash Match" } else { "Release Match" };
    Ok(format!(
        "Downloaded best {} subtitle ({}, score {}) -> {}",
        best.language.to_uppercase(),
        match_tag,
        best.score,
        saved_path
    ))
}

pub struct TranscoderState {
    pub process:           tokio::sync::Mutex<Option<std::process::Child>>,
    pub current_file:      tokio::sync::Mutex<Option<String>>,
    pub playout_start_sec: std::sync::atomic::AtomicU64,
    pub process_group_id:  std::sync::atomic::AtomicI32, // PGID for clean kill
    pub is_launching:      std::sync::atomic::AtomicBool,
}

#[derive(serde::Serialize, Clone)]
pub struct HlsStatus {
    pub is_streaming: bool,
    pub current_file: Option<String>,
    pub hls_url: String,
    pub playout_start_sec: f64,
}

pub fn url_encode(s: &str) -> String {
    let mut encoded = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            _ => {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
    }
    encoded
}

pub fn url_decode(s: &str) -> String {
    let mut bytes = Vec::new();
    let mut i = 0;
    let s_bytes = s.as_bytes();
    while i < s_bytes.len() {
        if s_bytes[i] == b'%' && i + 2 < s_bytes.len() {
            if let Ok(val) = u8::from_str_radix(std::str::from_utf8(&s_bytes[i+1..i+3]).unwrap_or(""), 16) {
                bytes.push(val);
                i += 3;
                continue;
            }
        }
        if s_bytes[i] == b'+' {
            bytes.push(b' ');
        } else {
            bytes.push(s_bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&bytes).to_string()
}

/// RAII drop guard ensuring `TranscoderState::is_launching` is always cleared even on early `?` or panic.
struct LaunchGuard<'a>(&'a std::sync::atomic::AtomicBool);
impl Drop for LaunchGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Reads at most the final `max_bytes` from a log file without loading multi-MB logs into RAM.
fn read_log_tail(path: &std::path::Path, max_bytes: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len > max_bytes {
        let _ = f.seek(SeekFrom::Start(len - max_bytes));
    }
    let mut buf = Vec::with_capacity(len.min(max_bytes) as usize);
    let _ = f.take(max_bytes).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Safely terminates and reaps the active FFmpeg transcoder while holding `state.process.lock()`.
/// Only issues `killpg` when the child is verified still alive and in its own session/PGID.
fn kill_transcoder_locked(
    proc_lock: &mut Option<std::process::Child>,
    pgid_atomic: &std::sync::atomic::AtomicI32,
) {
    use std::sync::atomic::Ordering;
    let pgid = pgid_atomic.swap(0, Ordering::SeqCst);
    if let Some(mut child) = proc_lock.take() {
        let still_alive = matches!(child.try_wait(), Ok(None));
        if still_alive {
            #[cfg(unix)]
            {
                // SAFETY: `getpgrp()` is a read-only POSIX syscall with no pointer arguments.
                let parent_pgid = unsafe { libc::getpgrp() };
                if pgid > 1 && pgid == child.id() as libc::pid_t && pgid != parent_pgid {
                    // SAFETY: `pgid` is verified live (`try_wait() == Ok(None)`), equals `child.id()`,
                    // and differs from `parent_pgid`, so `killpg` targets only the child's own group.
                    unsafe {
                        libc::killpg(pgid, libc::SIGKILL);
                    }
                }
            }
            let _ = child.kill();
        }
        let _ = child.wait();
    }
}

#[tauri::command]
pub async fn start_transcode(
    app_handle: tauri::AppHandle,
    state: State<'_, TranscoderState>,
    file_path: String,
    start_time_sec: f64,
    audio_track_index: Option<usize>,
    channel_id: Option<String>,
    force_restart: Option<bool>,
) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    if !start_time_sec.is_finite() || start_time_sec < 0.0 {
        return Err("Invalid start_time_sec parameter".to_string());
    }
    let canonical = std::fs::canonicalize(&file_path)
        .map_err(|e| format!("Invalid media file path: {}", e))?;
    if !canonical.is_file() {
        return Err("Transcode target is not a regular file".to_string());
    }
    let canonical_str = canonical.to_string_lossy().to_string();
    {
        let pool = app_handle.state::<SqlitePool>();
        let is_registered: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM media_files WHERE file_path = $1 OR file_path = $2"
        )
        .bind(&file_path)
        .bind(&canonical_str)
        .fetch_one(&*pool)
        .await
        .unwrap_or(0);
        if is_registered == 0 {
            return Err("Access denied: transcode target is not registered in library".to_string());
        }
    }
    let file_path = canonical_str;
    info!("start_transcode: file={} start_time_sec={} audio_track={:?}", file_path, start_time_sec, audio_track_index);

    let hls_dir = app_handle.path().app_data_dir()
        .map_err(|e| e.to_string())?
        .join("hls_out");
    let m3u8_path = hls_dir.join("stream.m3u8");
    let hls_url = "http://127.0.0.1:8098/hls/stream.m3u8".to_string();

    // Guard: if another launch is in-flight, bail out early — it will resolve for both callers
    if state.is_launching.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        info!("start_transcode: launch already in-flight, waiting for existing stream");
        let start = std::time::Instant::now();
        loop {
            if m3u8_path.exists() { return Ok(hls_url); }
            if start.elapsed().as_secs() > 15 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        return Ok(hls_url);
    }
    let _launch_guard = LaunchGuard(&state.is_launching);

    // 1. Check if already streaming this exact file (consistent lock order: process -> current_file)
    if !force_restart.unwrap_or(false) {
        let mut proc_lock = state.process.lock().await;
        let file_lock = state.current_file.lock().await;
        if let Some(ref cur_f) = *file_lock {
            if cur_f == &file_path && m3u8_path.exists() {
                if let Some(ref mut child) = *proc_lock {
                    if let Ok(None) = child.try_wait() {
                        return Ok(hls_url);
                    }
                }
            }
        }
    }

    // 2. Kill any prior transcoder process cleanly (including its verified process group)
    {
        let mut proc_lock = state.process.lock().await;
        kill_transcoder_locked(&mut proc_lock, &state.process_group_id);
        let mut file_lock = state.current_file.lock().await;
        *file_lock = None;
    }

    // 3. Clean HLS output directory
    if hls_dir.exists() {
        let _ = std::fs::remove_dir_all(&hls_dir);
    }
    std::fs::create_dir_all(&hls_dir).map_err(|e| e.to_string())?;

    // 4. Resolve bundled ffmpeg binary (cross-platform: macOS arm64/x64, Windows, Homebrew/PATH)
    let ffmpeg_bin: std::path::PathBuf = {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        let bundled_name = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            "binaries/ffmpeg-aarch64-apple-darwin"
        } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
            "binaries/ffmpeg-x86_64-apple-darwin"
        } else if cfg!(target_os = "windows") {
            "binaries/ffmpeg-x86_64-pc-windows-msvc.exe"
        } else {
            "binaries/ffmpeg"
        };

        if let Ok(res_dir) = app_handle.path().resource_dir() {
            candidates.push(res_dir.join(bundled_name));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(src_tauri) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
                candidates.push(src_tauri.join(bundled_name));
            }
        }
        candidates.push(std::path::PathBuf::from(crate::media_engine::find_ffmpeg()));

        candidates
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| std::path::PathBuf::from("ffmpeg"))
    };

    info!("start_transcode: ffmpeg binary path: {} (exists={})", ffmpeg_bin.display(), ffmpeg_bin.exists());

    // 5. Probe media and read hls_quality preset from SQLite settings
    let media_info = crate::media_engine::probe_universal_media(&file_path).await.ok();
    let is_4k = media_info.as_ref().map(|info| {
        info.video_streams.iter().any(|v| v.width > 1920 || v.height > 1080)
    }).unwrap_or(false);

    let hls_quality: String = {
        let pool = app_handle.state::<SqlitePool>();
        sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = 'hls_quality'")
            .fetch_optional(&*pool)
            .await
            .unwrap_or(None)
            .unwrap_or_else(|| "standard".to_string())
    };

    let segment_path_pattern = hls_dir.join("stream-%05d.ts").to_string_lossy().to_string();
    let m3u8_path_str = m3u8_path.to_string_lossy().to_string();

    // 6. Build ffmpeg args — `-readrate 1 -readrate_initial_burst 12 -readrate_catchup 1.5`
    //    burst-encodes the first 12s at full speed to build a healthy buffer immediately,
    //    paces at 1.0x real-time, and catches up at 1.5x after any CPU spike so 10-bit anime
    //    MKVs (e.g. BluRay) never stall or jump backward. `-pix_fmt yuv420p` guarantees 8-bit
    //    browser/WebKit compatibility even when the source MKV is 10-bit H.264/HEVC.
    let mut args: Vec<String> = vec![
        "-y".into(),
        "-nostdin".into(),
        "-loglevel".into(), "warning".into(),
        "-nostats".into(),
        "-protocol_whitelist".into(), "file".into(),
        "-fflags".into(), "+genpts".into(),
        "-threads".into(), "4".into(),
        "-readrate".into(), "1".into(),
        "-readrate_initial_burst".into(), "12".into(),
        "-readrate_catchup".into(), "1.5".into(),
        "-ss".into(), format!("{:.3}", start_time_sec),
        "-i".into(), file_path.clone(),
    ];
    // If a specific audio track was requested, add explicit stream mapping
    if let Some(audio_idx) = audio_track_index {
        args.extend([
            "-map".into(), "0:v:0".into(),
            "-map".into(), format!("0:a:{}", audio_idx),
        ]);
    }
    let hw_enc = crate::media_engine::detect_hw_h264_encoder();
    let push_h264_args = |args: &mut Vec<String>, target_br: &str, max_br: &str, buf_sz: &str, scale_vf: Option<&str>| {
        match hw_enc {
            Some("h264_videotoolbox") => {
                args.extend([
                    "-c:v".into(), "h264_videotoolbox".into(),
                    "-realtime".into(), "1".into(),
                    "-allow_sw".into(), "1".into(),
                    "-pix_fmt".into(), "yuv420p".into(),
                    "-profile:v".into(), "high".into(),
                    "-b:v".into(), target_br.into(),
                    "-maxrate".into(), max_br.into(),
                    "-bufsize".into(), buf_sz.into(),
                    "-g".into(), "96".into(),
                ]);
            }
            Some(win_hw) => {
                args.extend([
                    "-c:v".into(), win_hw.into(),
                    "-pix_fmt".into(), "yuv420p".into(),
                    "-b:v".into(), target_br.into(),
                    "-maxrate".into(), max_br.into(),
                    "-bufsize".into(), buf_sz.into(),
                    "-g".into(), "96".into(),
                ]);
            }
            None => {
                args.extend([
                    "-c:v".into(), "libx264".into(),
                    "-pix_fmt".into(), "yuv420p".into(),
                    "-profile:v".into(), "high".into(),
                    "-preset".into(), "superfast".into(),
                    "-b:v".into(), target_br.into(),
                    "-maxrate".into(), max_br.into(),
                    "-bufsize".into(), buf_sz.into(),
                    "-g".into(), "96".into(),
                    "-keyint_min".into(), "96".into(),
                    "-sc_threshold".into(), "0".into(),
                ]);
            }
        }
        if let Some(vf) = scale_vf {
            args.extend(["-vf".into(), vf.into()]);
        }
    };

    match hls_quality.as_str() {
        "passthrough" => {
            args.extend(["-c:v".into(), "copy".into()]);
        }
        "low" => {
            push_h264_args(&mut args, "1500k", "2000k", "4000k", Some("scale=-2:720"));
        }
        "high" => {
            push_h264_args(&mut args, "6000k", "7500k", "15000k", if is_4k { Some("scale=-2:1080") } else { None });
        }
        _ => {
            // "standard" (default)
            let target_br = if is_4k { "4500k" } else { "3200k" };
            let max_br = if is_4k { "6000k" } else { "4200k" };
            let buf_sz = if is_4k { "12000k" } else { "8400k" };
            push_h264_args(&mut args, target_br, max_br, buf_sz, if is_4k { Some("scale=-2:1080") } else { None });
        }
    }
    args.extend([
        "-c:a".into(), "aac".into(),
        "-b:a".into(), "128k".into(),
        "-ac".into(), "2".into(),
        "-ar".into(), "44100".into(),
        "-avoid_negative_ts".into(), "make_zero".into(),
        "-f".into(), "hls".into(),
        "-hls_init_time".into(), "1".into(),
        "-hls_time".into(), "4".into(),
        "-hls_list_size".into(), "20".into(),
        "-hls_delete_threshold".into(), "12".into(),
        // temp_file: atomic stream.m3u8 rename prevents partial reads across concurrent clients
        // delete_segments + delete_threshold: 80s live window + 12 extra segments prevents 404 stalls
        "-hls_flags".into(), "split_by_time+independent_segments+delete_segments+temp_file".into(),
        "-hls_segment_filename".into(), segment_path_pattern,
        m3u8_path_str,
    ]);

    info!("start_transcode: launching ffmpeg with args: {:?}", args);

    // 7. Pipe stderr to a log file so we can read it on failure
    let stderr_log = hls_dir.join("ffmpeg_stderr.log");
    let stderr_file = std::fs::File::create(&stderr_log)
        .map(std::process::Stdio::from)
        .unwrap_or_else(|_| std::process::Stdio::null());

    // Spawn ffmpeg in its own process group so we can kill the entire group cleanly.
    // pre_exec(setsid) runs after fork() but before exec() — making ffmpeg the session leader.
    let mut cmd = std::process::Command::new(&ffmpeg_bin);
    cmd.args(&args)
       .stdout(std::process::Stdio::null())
       .stderr(stderr_file);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `libc::setsid()` is POSIX async-signal-safe and takes no pointers.
        // Returning `Err` on `-1` prevents spawning in the parent's process group.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let child = cmd.spawn().map_err(|e| {
        format!("Failed to launch ffmpeg ({}): {}", ffmpeg_bin.display(), e)
    })?;

    // 8. Store process handle, PID file (for cross-platform orphan cleanup), verified PGID, and start offset
    {
        let _ = std::fs::write(hls_dir.join("ffmpeg.pid"), child.id().to_string());
        let mut proc_lock = state.process.lock().await;
        #[cfg(unix)]
        {
            // SAFETY: `getpgrp()` is a read-only POSIX syscall with no pointer arguments.
            let parent_pgid = unsafe { libc::getpgrp() };
            let child_pid = child.id() as libc::pid_t;
            // SAFETY: `getpgid(child_pid)` is a read-only POSIX syscall queried on a just-spawned PID.
            let pgid = unsafe { libc::getpgid(child_pid) };
            let verified_pgid = if pgid > 1 && pgid == child_pid && pgid != parent_pgid {
                pgid
            } else {
                0
            };
            state.process_group_id.store(verified_pgid, std::sync::atomic::Ordering::SeqCst);
            info!("start_transcode: ffmpeg pid={} pgid={}", child_pid, verified_pgid);
        }
        *proc_lock = Some(child);
        let mut file_lock = state.current_file.lock().await;
        *file_lock = Some(file_path.clone());
        // Store the start offset so TvClient can compute content position
        state.playout_start_sec.store(start_time_sec.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }

    // 9. Poll until m3u8 and first segment are ready (50ms stat poll for fast TTFF, timeout 15s)
    let first_seg_path = hls_dir.join("stream-00000.ts");
    let start_wait = std::time::Instant::now();
    loop {
        let has_m3u8 = m3u8_path.exists();
        let has_segment = first_seg_path
            .metadata()
            .map(|m| m.len() > 32_768)
            .unwrap_or(false);

        if has_m3u8 && has_segment { break; }

        {
            let mut proc_lock = state.process.lock().await;
            if let Some(ref mut child) = *proc_lock {
                if let Ok(Some(status)) = child.try_wait() {
                    let stderr_content = read_log_tail(&stderr_log, 8192);
                    let last_lines: String = stderr_content.lines().rev().take(10).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                    tracing::error!("ffmpeg stderr:\n{}", last_lines);
                    *proc_lock = None;
                    state.process_group_id.store(0, Ordering::SeqCst);
                    let mut file_lock = state.current_file.lock().await;
                    *file_lock = None;
                    return Err(format!("ffmpeg exited early (status={}). Last output:\n{}", status, last_lines));
                }
            }
        }

        if start_wait.elapsed().as_secs() > 15 {
            let stderr_content = read_log_tail(&stderr_log, 8192);
            let last_lines: String = stderr_content.lines().rev().take(10).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
            tracing::error!("ffmpeg stderr (timeout):\n{}", last_lines);
            // Kill and reap the stalled FFmpeg process so it never leaks in the background
            let mut proc_lock = state.process.lock().await;
            kill_transcoder_locked(&mut proc_lock, &state.process_group_id);
            let mut file_lock = state.current_file.lock().await;
            *file_lock = None;
            return Err(format!("ffmpeg HLS stream timed out after 15s. Last output:\n{}", last_lines));
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    state.is_launching.store(false, Ordering::SeqCst);

    // Write now-playing info (including audio tracks & subtitles) to global so the HLS server can serve it
    {
        if let Ok(mut h) = player_app_handle().lock() {
            *h = Some(app_handle.clone());
        }
        let pool = app_handle.state::<SqlitePool>();
        let active_ch = channel_id.unwrap_or_else(|| "chan_default".to_string());
        let active_audio_idx = audio_track_index.unwrap_or(0);
        let now_info: Option<NowPlayingInfo> = match get_playout_state(&pool, &active_ch, Utc::now()).await {
            Ok(ps) => {
                if let Some(active) = &ps.active_entry {
                    // Relative poster URL so LAN devices (phones/tablets/TVs) resolve it against the host IP
                    let poster_url = active.poster_path.as_ref().map(|p| {
                        format!("/api/poster?path={}", urlencoding_simple(p))
                    });
                    let next_title = ps.next_entry.as_ref().map(|n| n.item_title.clone());
                    let next_year  = ps.next_entry.as_ref().and_then(|n| n.year);

                    // Populate audio tracks directly from live media_info probe first (works even without ffprobe),
                    // falling back to stored SQLite audio_tracks metadata if unavailable.
                    let mut parsed_audio: Vec<NowPlayingAudioTrack> = Vec::new();
                    if let Some(ref info) = media_info {
                        for (idx, a) in info.audio_streams.iter().enumerate() {
                            let lang = if a.language.is_empty() || a.language == "und" {
                                format!("track{}", idx + 1)
                            } else {
                                a.language.clone()
                            };
                            let layout = if !a.channel_layout.is_empty() {
                                a.channel_layout.clone()
                            } else if a.channels >= 6 {
                                "5.1".to_string()
                            } else if a.channels == 1 {
                                "Mono".to_string()
                            } else {
                                "Stereo".to_string()
                            };
                            let title_part = a.title.as_ref().map(|t| format!(" — {}", t)).unwrap_or_default();
                            let label = format!(
                                "{} — {} ({}{})",
                                lang.to_uppercase(),
                                layout,
                                a.codec_name.to_uppercase(),
                                title_part
                            );
                            parsed_audio.push(NowPlayingAudioTrack { index: idx, label, lang });
                        }
                    }
                    if parsed_audio.is_empty() {
                        if let Some(ref raw_tracks) = active.audio_tracks {
                            let trimmed = raw_tracks.trim();
                            if trimmed.starts_with('[') {
                                if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(trimmed) {
                                    for (idx, v) in arr.iter().enumerate() {
                                        let lang = v.get("language").or_else(|| v.get("lang"))
                                            .and_then(|x| x.as_str()).unwrap_or("und").to_string();
                                        let title = v.get("title").or_else(|| v.get("codec"))
                                            .and_then(|x| x.as_str()).unwrap_or("");
                                        let label = if !title.is_empty() {
                                            format!("{} — {}", lang.to_uppercase(), title)
                                        } else {
                                            lang.to_uppercase()
                                        };
                                        parsed_audio.push(NowPlayingAudioTrack { index: idx, label, lang });
                                    }
                                }
                            } else if !trimmed.is_empty() {
                                for (idx, part) in trimmed.split(',').enumerate() {
                                    let p = part.trim();
                                    if !p.is_empty() {
                                        let lang = p.split_whitespace().next().unwrap_or(p).to_string();
                                        parsed_audio.push(NowPlayingAudioTrack {
                                            index: idx,
                                            label: p.to_string(),
                                            lang,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    if parsed_audio.is_empty() {
                        let lang = active.audio_language.clone().unwrap_or_else(|| "und".to_string());
                        let label = if lang == "und" || lang.is_empty() {
                            "Original Audio".to_string()
                        } else {
                            lang.to_uppercase()
                        };
                        parsed_audio.push(NowPlayingAudioTrack { index: 0, label, lang });
                    }

                    // Load available external subtitles for this media item & register safe ID -> path map
                    let mut sub_list: Vec<NowPlayingSubtitle> = Vec::new();
                    let mut sub_map = std::collections::HashMap::new();
                    if let Ok(sub_rows) = sqlx::query_as::<_, Subtitle>(
                        "SELECT id, media_item_id, language, subtitle_type, file_path, is_default \
                         FROM subtitles WHERE media_item_id = $1 ORDER BY is_default DESC, language ASC"
                    )
                    .bind(&active.entry.media_item_id)
                    .fetch_all(&*pool)
                    .await
                    {
                        for s in sub_rows {
                            let label = match s.language.to_lowercase().as_str() {
                                "en" | "eng" => "English".to_string(),
                                "fr" | "fre" | "fra" => "Français".to_string(),
                                "es" | "spa" => "Español".to_string(),
                                "de" | "ger" | "deu" => "Deutsch".to_string(),
                                "it" | "ita" => "Italiano".to_string(),
                                "pl" | "pol" => "Polski".to_string(),
                                "ja" | "jpn" => "日本語".to_string(),
                                "ko" | "kor" => "한국어".to_string(),
                                "zh" | "chi" | "zho" => "中文".to_string(),
                                other => other.to_uppercase(),
                            };
                            sub_map.insert(s.id.clone(), s.file_path.clone());
                            sub_list.push(NowPlayingSubtitle {
                                id: s.id,
                                lang: s.language,
                                label,
                            });
                        }
                    }
                    // Also include text-based embedded MKV/MP4 subtitle streams for the web browser player
                    if let Some(ref info) = media_info {
                        for sub_stream in &info.subtitle_streams {
                            if !is_text_subtitle_codec(&sub_stream.codec_name) {
                                continue;
                            }
                            let idx = sub_stream.subtitle_stream_index;
                            let sub_id = format!("embedded_{}", idx);
                            let lang = if sub_stream.language.is_empty() || sub_stream.language == "und" {
                                format!("track{}", idx + 1)
                            } else {
                                sub_stream.language.clone()
                            };
                            let title_suffix = sub_stream.title.as_ref().map(|t| format!(" — {}", t)).unwrap_or_default();
                            let label = format!("{} (MKV{})", lang.to_uppercase(), title_suffix);
                            sub_map.insert(sub_id.clone(), format!("embedded::{}::{}", idx, file_path));
                            sub_list.push(NowPlayingSubtitle {
                                id: sub_id,
                                lang,
                                label,
                            });
                        }
                    }
                    if let Ok(mut guard) = now_playing_sub_paths().lock() {
                        *guard = sub_map;
                    }

                    // Load persisted subtitle style & UI language from SQLite so /player matches Settings immediately
                    if let Ok(sub_rows) = sqlx::query(
                        "SELECT key, value FROM settings WHERE key IN ('sub_font_size','sub_position','sub_color','sub_bg_enabled','app_language')"
                    )
                    .fetch_all(&*pool)
                    .await {
                        for r in sub_rows {
                            let k: String = r.get("key");
                            let v: String = r.get("value");
                            update_subtitle_style_cache(&k, &v);
                        }
                    }
                    let current_sub_style = subtitle_style_global().lock().map(|g| g.clone()).unwrap_or_default();
                    let current_app_lang = app_language_global().lock().map(|g| g.clone()).unwrap_or_else(|_| "en".to_string());

                    Some(NowPlayingInfo {
                        title:      active.item_title.clone(),
                        media_type: active.media_type.clone(),
                        year:       active.year,
                        director:   active.director.clone(),
                        synopsis:   active.synopsis.clone(),
                        poster_url,
                        duration:   active.duration,
                        position:   start_time_sec,
                        next_title,
                        next_year,
                        started_at: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs_f64())
                            .unwrap_or(0.0),
                        audio_tracks: parsed_audio,
                        active_audio_track: active_audio_idx,
                        subtitles: sub_list,
                        sub_style: current_sub_style,
                        app_lang: current_app_lang,
                        file_path: file_path.clone(),
                        channel_id: active_ch.clone(),
                    })
                } else {
                    None
                }
            }
            Err(_) => None,
        };
        set_now_playing(now_info);
    }

    Ok(hls_url)
}

#[tauri::command]
pub async fn get_hls_status(state: State<'_, TranscoderState>) -> Result<HlsStatus, String> {
    let current_file = state.current_file.lock().await.clone();
    let playout_start_sec = f64::from_bits(state.playout_start_sec.load(std::sync::atomic::Ordering::Relaxed));
    let is_streaming = {
        let mut proc_lock = state.process.lock().await;
        if let Some(ref mut child) = *proc_lock {
            matches!(child.try_wait(), Ok(None))
        } else {
            false
        }
    };

    Ok(HlsStatus {
        is_streaming,
        current_file,
        hls_url: "http://127.0.0.1:8098/hls/stream.m3u8".to_string(),
        playout_start_sec,
    })
}

#[tauri::command]
pub async fn stop_transcode(
    app_handle: tauri::AppHandle,
    state: State<'_, TranscoderState>
) -> Result<(), String> {
    info!("stop_transcode: killing ffmpeg transcoder process and cleaning buffers");

    // Acquire locks in canonical order (process -> current_file) and only killpg while child is live
    {
        let mut proc_lock = state.process.lock().await;
        kill_transcoder_locked(&mut proc_lock, &state.process_group_id);
        let mut file_lock = state.current_file.lock().await;
        *file_lock = None;
    }

    if let Ok(data_dir) = app_handle.path().app_data_dir() {
        let hls_dir = data_dir.join("hls_out");
        if hls_dir.exists() {
            let _ = std::fs::remove_dir_all(&hls_dir);
        }
    }

    Ok(())
}

pub fn cleanup_orphaned_ffmpeg(app_data_dir: Option<&std::path::Path>) {
    info!("Cleaning up any orphaned ffmpeg background processes...");
    if let Some(dir) = app_data_dir {
        let pid_path = dir.join("hls_out").join("ffmpeg.pid");
        if let Ok(pid_str) = std::fs::read_to_string(&pid_path) {
            if let Ok(pid) = pid_str.trim().parse::<u32>() {
                #[cfg(unix)]
                {
                    // Verify PID still belongs to an ffmpeg process before killing (prevents PID-reuse hazard)
                    let is_ffmpeg = std::process::Command::new("ps")
                        .args(["-p", &pid.to_string(), "-o", "comm="])
                        .output()
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("ffmpeg"))
                        .unwrap_or(false);
                    if is_ffmpeg {
                        let _ = std::process::Command::new("kill")
                            .args(["-9", &pid.to_string()])
                            .output();
                    }
                }
                #[cfg(windows)]
                {
                    let is_ffmpeg = std::process::Command::new("tasklist")
                        .args(["/FI", &format!("PID eq {}", pid), "/FO", "CSV", "/NH"])
                        .output()
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("ffmpeg"))
                        .unwrap_or(false);
                    if is_ffmpeg {
                        let _ = std::process::Command::new("taskkill")
                            .args(["/F", "/PID", &pid.to_string()])
                            .output();
                    }
                }
            }
            let _ = std::fs::remove_file(&pid_path);
        }
    }
}

/// Minimal percent-encode for filesystem paths in query strings (no external deps).
fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9'
            | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(byte as char);
            }
            other => {
                out.push('%');
                out.push(char::from_digit((other >> 4) as u32, 16).unwrap_or('0').to_ascii_uppercase());
                out.push(char::from_digit((other & 0xf) as u32, 16).unwrap_or('0').to_ascii_uppercase());
            }
        }
    }
    out
}

/// Minimal percent-decode for query-string values (UTF-8 safe, preserves literal `+` for file paths).
fn percent_decode_simple(s: &str) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (
                char::from(bytes[i + 1]).to_digit(16),
                char::from(bytes[i + 2]).to_digit(16),
            ) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Validates that a requested local media file path is a canonical regular file
/// registered in the SQLite `media_files` table (prevents arbitrary file read & symlink bypass).
fn validate_registered_media_file(raw_path: &str, allowed_extensions: &[&str]) -> Option<(std::path::PathBuf, String)> {
    if raw_path.is_empty() || raw_path.contains("..") {
        return None;
    }
    let ext = raw_path.rsplit('.').next().unwrap_or("").to_lowercase();
    if !allowed_extensions.contains(&ext.as_str()) {
        return None;
    }
    let canonical = std::fs::canonicalize(raw_path).ok()?;
    if !canonical.is_file() {
        return None;
    }
    let canonical_ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !allowed_extensions.contains(&canonical_ext.as_str()) {
        return None;
    }
    let app_h = player_app_handle().lock().ok().and_then(|h| h.clone())?;
    let pool = app_h.try_state::<SqlitePool>()?.inner().clone();
    let canonical_str = canonical.to_string_lossy().to_string();
    let raw_owned = raw_path.to_string();
    let is_registered = tauri::async_runtime::block_on(async move {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM media_files WHERE file_path = $1 OR file_path = $2"
        )
        .bind(&raw_owned)
        .bind(&canonical_str)
        .fetch_one(&pool)
        .await
        .unwrap_or(0);
        count > 0
    });
    if is_registered {
        Some((canonical, canonical_ext))
    } else {
        None
    }
}

fn is_allowed_local_host(req: &str) -> bool {
    match extract_http_header(req, "Host") {
        Some(host) => {
            let lower = host.to_ascii_lowercase();
            matches!(lower.as_str(), "127.0.0.1:8098" | "localhost:8098" | "[::1]:8098")
        }
        None => true, // HTTP/1.0 without Host
    }
}

/// Allowlist-based CORS origin resolver for the local HTTP/HLS server (no wildcard `*`).
fn extract_http_header<'a>(req: &'a str, header_name: &str) -> Option<&'a str> {
    for line in req.lines().skip(1) {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(header_name) {
                return Some(v.trim());
            }
        }
    }
    None
}

fn is_trusted_player_origin(req: &str) -> bool {
    match extract_http_header(req, "Origin") {
        Some(origin) => matches!(
            origin,
            "http://127.0.0.1:8098"
                | "http://localhost:8098"
                | "http://localhost:1420"
                | "http://127.0.0.1:1420"
                | "tauri://localhost"
                | "http://tauri.localhost"
                | "https://tauri.localhost"
        ),
        None => false,
    }
}

fn resolve_allowed_cors_origin(req: &str) -> &'static str {
    if let Some(origin) = extract_http_header(req, "Origin") {
        match origin {
            "http://127.0.0.1:8098" => return "http://127.0.0.1:8098",
            "http://localhost:8098" => return "http://localhost:8098",
            "http://localhost:1420" => return "http://localhost:1420",
            "http://127.0.0.1:1420" => return "http://127.0.0.1:1420",
            "tauri://localhost" => return "tauri://localhost",
            "http://tauri.localhost" => return "http://tauri.localhost",
            "https://tauri.localhost" => return "https://tauri.localhost",
            _ => {}
        }
    }
    "http://127.0.0.1:8098"
}

/// Safe HTTP `Range: bytes=...` parser preventing integer underflow when `range_start > range_end`
/// or `range_end >= file_size`. Returns `Ok(None)` if no Range header, `Ok(Some((start, end)))`
/// for a valid clamped range, or `Err(())` for `416 Range Not Satisfiable`.
fn parse_byte_range(req: &str, file_size: u64) -> Result<Option<(u64, u64)>, ()> {
    for line in req.lines() {
        let lower = line.to_lowercase();
        if let Some(range_val) = lower.strip_prefix("range: bytes=") {
            if file_size == 0 {
                return Err(());
            }
            let max_end = file_size - 1;
            let range_val = range_val.trim();
            let parts: Vec<&str> = range_val.split('-').collect();
            if parts.len() != 2 {
                return Err(());
            }
            let (start, end) = if parts[0].is_empty() && !parts[1].is_empty() {
                let suffix_len = parts[1].parse::<u64>().map_err(|_| ())?;
                if suffix_len == 0 {
                    return Err(());
                }
                (file_size.saturating_sub(suffix_len), max_end)
            } else {
                let s = parts[0].parse::<u64>().map_err(|_| ())?;
                let e = if parts[1].is_empty() {
                    max_end
                } else {
                    parts[1].parse::<u64>().map_err(|_| ())?.min(max_end)
                };
                (s, e)
            };
            if start >= file_size || start > end {
                return Err(());
            }
            return Ok(Some((start, end)));
        }
    }
    Ok(None)
}

/// Canonicalize and validate that a requested poster image resides strictly inside `posters_dir`
/// and has an allowed image extension.
fn validate_poster_path(raw_target: &str, posters_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    if raw_target.contains("..") {
        return None;
    }
    let lower = raw_target.to_lowercase();
    if !(lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png") || lower.ends_with(".webp")) {
        return None;
    }
    let canon_dir = std::fs::canonicalize(posters_dir).ok()?;
    let canon_target = std::fs::canonicalize(raw_target).ok()?;
    if canon_target.starts_with(&canon_dir) && canon_target.is_file() {
        Some(canon_target)
    } else {
        None
    }
}

const MAX_CONCURRENT_HTTP_CONNS: usize = 64;

struct ConnGuard(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

pub fn start_hls_server(hls_dir: std::path::PathBuf) {
    use std::net::TcpListener;
    use std::io::{Read, Write, Seek};
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

    std::thread::spawn(move || {
        let listener = match TcpListener::bind("127.0.0.1:8098") {
            Ok(l) => l,
            Err(e) => {
                tracing::error!("Failed to bind HLS CORS proxy server: {}", e);
                return;
            }
        };

        let active_conns = Arc::new(AtomicUsize::new(0));

        for stream in listener.incoming() {
            let mut stream = match stream {
                Ok(s) => s,
                Err(_) => continue,
            };

            let prev = active_conns.fetch_add(1, Ordering::SeqCst);
            if prev >= MAX_CONCURRENT_HTTP_CONNS {
                active_conns.fetch_sub(1, Ordering::SeqCst);
                let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nConnection: close\r\n\r\n");
                continue;
            }

            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(3)));

            let hls_dir = hls_dir.clone();
            let conn_counter = Arc::clone(&active_conns);
            std::thread::spawn(move || {
                let _conn_guard = ConnGuard(conn_counter);
                let mut buffer = [0u8; 16384];
                let mut total_read = 0usize;
                let read_deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
                loop {
                    if total_read >= buffer.len() {
                        let _ = stream.write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        return;
                    }
                    match stream.read(&mut buffer[total_read..]) {
                        Ok(0) => break,
                        Ok(n) => {
                            total_read += n;
                            if buffer[..total_read].windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                            if std::time::Instant::now() >= read_deadline {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                if total_read == 0 {
                    return;
                }

                let req = String::from_utf8_lossy(&buffer[..total_read]);
                if !is_allowed_local_host(&req) {
                    let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                }
                let first_line = match req.lines().next() {
                    Some(l) => l,
                    None => return,
                };

                let parts: Vec<&str> = first_line.split_whitespace().collect();
                if parts.len() < 2 {
                    return;
                }

                let method = parts[0];
                let raw_path = parts[1]; // e.g. "/hls/stream.m3u8?t=12345"
                let path = raw_path.split('?').next().unwrap_or(raw_path);
                let cors_origin = resolve_allowed_cors_origin(&req);
                let posters_dir = hls_dir
                    .parent()
                    .map(|p| p.join("posters"))
                    .unwrap_or_else(|| hls_dir.clone());

                // Handle CORS OPTIONS preflight request (strict origin allowlist)
                if method == "OPTIONS" {
                    let response = format!(
                        "HTTP/1.1 204 No Content\r\n\
                         Access-Control-Allow-Origin: {}\r\n\
                         Vary: Origin\r\n\
                         Access-Control-Allow-Methods: GET, POST, OPTIONS, HEAD\r\n\
                         Access-Control-Allow-Headers: Range, Content-Type, X-Szklana-Action\r\n\
                         Access-Control-Max-Age: 86400\r\n\
                         Connection: close\r\n\r\n",
                        cors_origin
                    );
                    let _ = stream.write_all(response.as_bytes());
                    return;
                }

                let is_head = method == "HEAD";

                // Endpoint A: /assets/hls.min.js — locally bundled pinned hls.js (zero external CDN dependency)
                if path == "/assets/hls.min.js" {
                    let bytes: &[u8] = include_bytes!("../assets/hls.min.js");
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\n\
                         Access-Control-Allow-Origin: {}\r\n\
                         Vary: Origin\r\n\
                         Content-Type: application/javascript; charset=utf-8\r\n\
                         Content-Length: {}\r\n\
                         Cache-Control: public, max-age=86400\r\n\
                         Connection: close\r\n\r\n",
                        cors_origin, bytes.len()
                    );
                    let _ = stream.write_all(headers.as_bytes());
                    if !is_head { let _ = stream.write_all(bytes); }
                    return;
                }

                // Endpoint F: /api/favicon & /favicon.ico — serves active celebration icon or default flaticon
                if path == "/api/favicon" || path == "/favicon.ico" {
                    let custom_bytes = active_theme_icon_bytes().lock().ok().and_then(|g| g.clone());
                    let bytes: Vec<u8> = match custom_bytes {
                        Some(b) if !b.is_empty() => b,
                        _ => include_bytes!("../icons/Szklana_Skryznka.png").to_vec(),
                    };
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\n\
                         Access-Control-Allow-Origin: {}\r\n\
                         Vary: Origin\r\n\
                         Content-Type: image/png\r\n\
                         Content-Length: {}\r\n\
                         Cache-Control: no-cache\r\n\
                         Connection: close\r\n\r\n",
                        cors_origin, bytes.len()
                    );
                    let _ = stream.write_all(headers.as_bytes());
                    if !is_head { let _ = stream.write_all(&bytes); }
                    return;
                }

                // Endpoint P: Browser Player Page
                if path == "/player" || path == "/player/" {
                    let html = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <link rel="icon" type="image/png" href="/api/favicon" />
  <title>Szklana Skrzynka — Live</title>
  <style>
    *, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }
    :root {
      --accent: #06b6d4; --bg: #09090f; --surface: #111118;
      --border: #1f1f2e; --text: #e2e8f0; --muted: #6b7280;
      font-family: 'Inter', system-ui, -apple-system, sans-serif;
    }
    html, body { height: 100%; background: var(--bg); color: var(--text); overflow: hidden; }
    #app { display: flex; flex-direction: column; height: 100%; }

    /* TOP BAR */
    #topbar {
      display: flex; align-items: center; justify-content: space-between;
      padding: 10px 20px; background: var(--surface);
      border-bottom: 1px solid var(--border); flex-shrink: 0;
    }
    .logo { display: flex; align-items: center; gap: 10px; }
    .logo svg { width: 22px; height: 22px; }
    .logo h1 { font-size: 15px; font-weight: 700; letter-spacing: .04em; color: var(--accent); }
    .live-badge {
      display: flex; align-items: center; gap: 6px; font-size: 11px; font-weight: 700;
      letter-spacing: .08em; color: #f87171;
    }
    .live-badge.on { color: #4ade80; }
    .dot { width: 7px; height: 7px; border-radius: 50%; background: currentColor; }
    .dot.pulse { animation: pulse 1.4s ease-in-out infinite; }
    @keyframes pulse { 0%,100%{ opacity:1; transform:scale(1); } 50%{ opacity:.4; transform:scale(.8); } }

    /* VIDEO */
    #video-wrap {
      flex: 1; position: relative; background: #000; display: flex;
      align-items: center; justify-content: center; overflow: hidden;
    }
    #video-wrap.cursor-hidden { cursor: none; }
    video { width: 100%; height: 100%; object-fit: contain; display: block; }
    video::cue {
      background: rgba(0,0,0,.78); color: #fff; font-size: 1.05em;
      font-weight: 600; text-shadow: 0 2px 6px rgba(0,0,0,.95);
      line-height: 1.4;
    }

    /* UNIFIED CINEMATIC OVERLAY (zero overlap between metadata & buttons; auto-hides after 5s idle) */
    #overlay {
      position: absolute; bottom: 0; left: 0; right: 0; z-index: 15;
      opacity: 0; transition: opacity .32s ease; pointer-events: none;
      display: flex; flex-direction: column;
    }
    #video-wrap.ui-visible #overlay,
    #overlay:focus-within {
      opacity: 1; pointer-events: auto;
    }
    #overlay-grad {
      position: absolute; inset: 0; pointer-events: none;
      background: linear-gradient(to top, rgba(5,7,12,.96) 0%, rgba(5,7,12,.78) 55%, rgba(5,7,12,.25) 82%, transparent 100%);
    }
    #overlay-content {
      position: relative; z-index: 1; display: flex; align-items: flex-end; gap: 18px;
      padding: 56px 26px 12px;
    }
    #ov-poster {
      width: 68px; height: 96px; border-radius: 8px; overflow: hidden;
      border: 1px solid rgba(255,255,255,.16); flex-shrink: 0;
      background: var(--surface); display: none;
    }
    #ov-poster img { width: 100%; height: 100%; object-fit: cover; }
    #ov-poster.visible { display: block; }
    #ov-info { flex: 1; min-width: 0; }
    #ov-title { font-size: 20px; font-weight: 800; line-height: 1.2; margin-bottom: 3px;
                text-shadow: 0 2px 8px rgba(0,0,0,.85); }
    #ov-dir   { font-size: 12px; color: var(--accent); font-weight: 600; margin-bottom: 4px; }
    #ov-synopsis { font-size: 11px; color: #d1d5db; line-height: 1.45; max-width: 640px;
                   display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical;
                   overflow: hidden; margin-bottom: 6px; }
    #ov-badges { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; margin-bottom: 8px; }
    .badge { font-size: 9px; font-weight: 700; letter-spacing: .07em; text-transform: uppercase;
             padding: 2px 7px; border-radius: 4px; }
    .badge-type { background: rgba(6,182,212,.15); color: #67e8f9; border: 1px solid rgba(6,182,212,.35); }
    .badge-year { color: #9ca3af; font-family: monospace; font-size: 10px; }

    /* DEDICATED CONTROL BAR (sits cleanly below metadata — always visible & easy to click) */
    #controls {
      position: relative; z-index: 2;
      display: flex; align-items: center; gap: 10px; flex-wrap: wrap;
      padding: 10px 26px 18px;
      background: rgba(9, 11, 18, 0.72);
      backdrop-filter: blur(8px);
      border-top: 1px solid rgba(255,255,255,.08);
    }
    #controls button {
      display: inline-flex; align-items: center; gap: 6px;
      background: rgba(255,255,255,.14); border: 1px solid rgba(255,255,255,.18);
      color: #f8fafc; border-radius: 7px; padding: 8px 13px;
      font-size: 12px; font-weight: 600; cursor: pointer;
      transition: background .15s, border-color .15s, transform .1s;
      white-space: nowrap;
    }
    #controls button:hover { background: rgba(255,255,255,.26); border-color: rgba(255,255,255,.34); }
    #controls button:active { transform: scale(.97); }
    #controls button.active {
      background: rgba(6,182,212,.25); border-color: rgba(6,182,212,.65); color: #67e8f9;
    }
    #vol-group { display: inline-flex; align-items: center; gap: 8px; }
    #vol { -webkit-appearance: none; height: 5px; border-radius: 3px; background: rgba(255,255,255,.32); cursor: pointer; width: 88px; }
    #vol::-webkit-slider-thumb { -webkit-appearance: none; width: 14px; height: 14px; border-radius: 50%; background: var(--accent); cursor: pointer; }
    .ctrl-spacer { flex: 1; min-width: 8px; }
    #qlabel { font-size: 11px; color: #9ca3af; font-family: monospace; }

    /* POPUP MENUS FOR LANGUAGE (AUDIO) & SUBTITLES */
    .menu-wrap { position: relative; display: inline-flex; }
    .popup-menu {
      position: absolute; bottom: calc(100% + 10px); right: 0; min-width: 195px;
      background: rgba(15, 18, 28, 0.96); backdrop-filter: blur(12px);
      border: 1px solid rgba(255,255,255,.18); border-radius: 10px;
      padding: 6px; box-shadow: 0 12px 32px rgba(0,0,0,.75);
      display: none; flex-direction: column; gap: 3px; z-index: 30;
    }
    .popup-menu.open { display: flex; }
    .popup-title {
      font-size: 10px; font-weight: 700; letter-spacing: .08em; text-transform: uppercase;
      color: var(--accent); padding: 4px 10px 6px; border-bottom: 1px solid rgba(255,255,255,.08);
      margin-bottom: 2px;
    }
    .popup-menu button.menu-opt {
      width: 100%; justify-content: space-between; text-align: left;
      background: transparent; border: 1px solid transparent;
      padding: 7px 10px; font-size: 12px; font-weight: 500; border-radius: 6px;
    }
    .popup-menu button.menu-opt:hover { background: rgba(255,255,255,.12); border-color: transparent; }
    .popup-menu button.menu-opt.selected {
      background: rgba(6,182,212,.22); border-color: rgba(6,182,212,.45); color: #67e8f9; font-weight: 700;
    }
    .menu-empty { font-size: 11px; color: #9ca3af; padding: 6px 10px; }

    /* CENTERED CLASSY AUTOPLAY UNMUTE CARD (shown only when browser blocks unmuted autoplay) */
    #unmute-banner {
      position: absolute; top: 50%; left: 50%; transform: translate(-50%, -50%);
      z-index: 25; display: none; flex-direction: column; align-items: center; gap: 6px;
      background: rgba(10, 13, 20, 0.78); backdrop-filter: blur(20px); -webkit-backdrop-filter: blur(20px);
      color: #f8fafc; border: 1px solid rgba(255,255,255,.22); border-radius: 18px;
      padding: 20px 34px; cursor: pointer; text-align: center;
      box-shadow: 0 24px 60px rgba(0,0,0,.72), inset 0 1px 0 rgba(255,255,255,.12);
      transition: transform .22s ease, background .22s ease, border-color .22s ease;
    }
    #unmute-banner:hover {
      transform: translate(-50%, -50%) scale(1.03);
      background: rgba(15, 20, 32, 0.88);
      border-color: rgba(255,255,255,.4);
    }
    #unmute-banner.show { display: inline-flex; }
    .unmute-icon {
      width: 40px; height: 40px; border-radius: 999px;
      display: flex; align-items: center; justify-content: center;
      background: rgba(255,255,255,.08); border: 1px solid rgba(255,255,255,.16);
      font-size: 18px; margin-bottom: 2px;
    }
    #unmute-title { font-size: 14px; font-weight: 700; letter-spacing: .02em; color: #f8fafc; }
    #unmute-sub   { font-size: 11px; font-weight: 400; letter-spacing: .03em; color: rgba(226,232,240,.68); }

    /* FIRST 2 MINUTES MOVIE INTRO CARD (Title + Description) */
    #intro-card {
      position: absolute; bottom: 26px; left: 26px; z-index: 12;
      max-width: 480px; padding: 14px 18px; border-radius: 12px;
      background: rgba(8, 10, 16, 0.82); backdrop-filter: blur(10px);
      border: 1px solid rgba(255,255,255,.15); box-shadow: 0 14px 36px rgba(0,0,0,.65);
      opacity: 0; transform: translateY(10px); pointer-events: none;
      transition: opacity .5s ease, transform .5s ease;
    }
    #intro-card.show { opacity: 1; transform: translateY(0); }
    #video-wrap.ui-visible #intro-card { opacity: 0; transform: translateY(10px); }
    #intro-kicker { font-size: 10px; font-weight: 700; letter-spacing: .1em; text-transform: uppercase; color: var(--accent); margin-bottom: 4px; font-family: monospace; }
    #intro-title  { font-size: 19px; font-weight: 800; color: #fff; line-height: 1.2; margin-bottom: 5px; }
    #intro-desc   { font-size: 12px; color: #d1d5db; line-height: 1.45; display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }

    /* INFO BAR */
    #infobar {
      display: flex; align-items: center; gap: 16px; padding: 8px 20px;
      background: var(--surface); border-top: 1px solid var(--border);
      flex-shrink: 0; font-size: 12px;
    }
    #on-now { font-weight: 600; }
    #next-up { color: var(--muted); }
    #next-up span { color: var(--accent); }
    #clock { margin-left: auto; font-variant-numeric: tabular-nums; color: var(--muted); }

    /* FULLSCREEN OVERLAY (covers entire screen while loading/waiting) */
    #overlay-screen {
      position: absolute; inset: 0; background: var(--bg);
      display: flex; flex-direction: column; align-items: center;
      justify-content: center; gap: 18px; z-index: 20; text-align: center; padding: 24px;
    }
    #overlay-screen.hidden { display: none; }
    .spinner { width: 44px; height: 44px; border: 3px solid var(--border); border-top-color: var(--accent); border-radius: 50%; animation: spin .85s linear infinite; }
    @keyframes spin { to { transform: rotate(360deg); } }
    #status-icon { font-size: 36px; display: none; }
    #status-icon.show { display: block; }
    #status-title { font-size: 18px; font-weight: 700; }
    #status-msg   { font-size: 13px; color: var(--muted); max-width: 380px; line-height: 1.6; }
    #retry-btn {
      display: none; margin-top: 4px; padding: 9px 22px;
      background: var(--accent); color: #000; border: none; border-radius: 7px;
      font-weight: 700; font-size: 13px; cursor: pointer;
    }
    #retry-btn.show { display: inline-block; }
    #debug-detail { font-size: 10px; color: #374151; margin-top: 6px; font-family: monospace; }
  </style>
</head>
<body>
<div id="app">
  <div id="topbar">
    <div class="logo">
      <img src="/api/favicon" alt="Szklana Skrzynka" style="width:24px;height:24px;object-fit:contain;border-radius:4px;" />
      <h1>Szklana Skrzynka</h1>
    </div>
    <div class="live-badge" id="live-badge"><div class="dot"></div> OFFLINE</div>
  </div>

  <div id="video-wrap">
    <!-- Full-screen state overlay (loading / waiting / error) -->
    <div id="overlay-screen">
      <div class="spinner" id="spinner"></div>
      <div id="status-icon"></div>
      <div id="status-title">Connecting…</div>
      <div id="status-msg">Looking for the HLS stream on port 8098.</div>
      <button id="retry-btn" onclick="manualRetry()">Try Again</button>
      <div id="debug-detail"></div>
    </div>

    <video id="player" autoplay playsinline crossorigin="anonymous"></video>

    <button id="unmute-banner" onclick="unmuteNow()">
      <span class="unmute-icon">🔇</span>
      <span id="unmute-title">Click anywhere to enable sound</span>
      <span id="unmute-sub">Tap or press any key to unmute</span>
    </button>

    <div id="intro-card">
      <div id="intro-kicker">NOW PLAYING</div>
      <div id="intro-title"></div>
      <div id="intro-desc"></div>
    </div>

    <div id="overlay">
      <div id="overlay-grad"></div>
      <div id="overlay-content">
        <div id="ov-poster"><img id="ov-poster-img" src="" alt="" /></div>
        <div id="ov-info">
          <div id="ov-title">—</div>
          <div id="ov-dir"></div>
          <div id="ov-synopsis"></div>
          <div id="ov-badges"></div>
        </div>
      </div>

      <div id="controls">
        <button id="btn-play" onclick="togglePlay()" title="Play / Pause">⏸ Pause</button>
        <button id="btn-sync" onclick="syncLive()" title="Jump to Live Edge">↻ Live</button>
        <div id="vol-group">
          <button id="btn-mute" onclick="toggleMute()" title="Mute / Unmute">🔊</button>
          <input id="vol" type="range" min="0" max="1" step="0.02" value="1" oninput="setVol(this.value)" aria-label="Volume" />
        </div>
        <div class="ctrl-spacer"></div>
        <div class="menu-wrap">
          <button id="btn-audio" onclick="toggleMenu('audio-menu', event)" title="Audio Language">🌐 Audio</button>
          <div id="audio-menu" class="popup-menu">
            <div class="popup-title">Audio Language</div>
            <div id="audio-menu-list"><div class="menu-empty">Original Audio</div></div>
          </div>
        </div>
        <div class="menu-wrap">
          <button id="btn-subs" onclick="toggleMenu('subs-menu', event)" title="Subtitles">💬 Subtitles</button>
          <div id="subs-menu" class="popup-menu">
            <div class="popup-title">Subtitles</div>
            <div id="subs-menu-list"><button class="menu-opt selected" onclick="selectSubtitle(null)"><span>Off</span><span>✓</span></button></div>
          </div>
        </div>
        <span id="qlabel">HLS</span>
        <button id="btn-fs" onclick="toggleFs()" title="Fullscreen">⛶ Fullscreen</button>
      </div>
    </div>
  </div>

  <div id="infobar">
    <span id="on-now">Waiting for programme info…</span>
    <span id="next-up"></span>
    <span id="clock"></span>
  </div>
</div>

<script>
  const STREAM     = '/hls/stream.m3u8';
  const API        = '/api/now-playing';
  const SUB_API    = '/api/subtitle';
  const AUDIO_API  = '/api/switch-audio';
  const HLS_CDN    = '/assets/hls.min.js';

  const video    = document.getElementById('player');
  const spinner  = document.getElementById('spinner');
  const icon     = document.getElementById('status-icon');
  const title    = document.getElementById('status-title');
  const msg      = document.getElementById('status-msg');
  const retryBtn = document.getElementById('retry-btn');
  const badge    = document.getElementById('live-badge');
  const dbg      = document.getElementById('debug-detail');

  let hls = null, retryTimer = null, retryCount = 0, playing = false;

  /* ── State helpers ───────────────────────────────── */
  function setState(state, detail) {
    const os = document.getElementById('overlay-screen');
    switch (state) {
      case 'loading':
        os.classList.remove('hidden');
        spinner.style.display = 'block'; icon.className = '';
        title.textContent = detail || 'Connecting…';
        msg.textContent = 'Looking for the HLS stream on port 8098.';
        retryBtn.className = ''; dbg.textContent = '';
        setLive(false);
        break;
      case 'waiting':
        os.classList.remove('hidden');
        spinner.style.display = 'block'; icon.className = '';
        title.textContent = 'Waiting for stream…';
        msg.textContent = detail || 'The broadcast has not started yet. The player will connect automatically once a channel is started in the Szklana Skrzynka app.';
        retryBtn.className = 'show'; dbg.textContent = '';
        setLive(false);
        break;
      case 'live':
        os.classList.add('hidden');
        setLive(true);
        playing = true;
        break;
      case 'error':
        os.classList.remove('hidden');
        spinner.style.display = 'none';
        icon.textContent = '⚠️'; icon.className = 'show';
        title.textContent = 'Cannot play this stream';
        msg.textContent = detail || 'A media error occurred. Try a different quality preset (Standard or High) in the Szklana Skrzynka Settings.';
        retryBtn.className = 'show'; dbg.textContent = '';
        setLive(false);
        break;
    }
  }

  function setLive(on) {
    badge.className = 'live-badge' + (on ? ' on' : '');
    badge.querySelector('.dot').className = 'dot' + (on ? ' pulse' : '');
    badge.childNodes[1].textContent = on ? ' LIVE' : ' OFFLINE';
  }

  function setDebug(text) { dbg.textContent = text; }

  /* ── hls.js dynamic loader ───────────────────────── */
  function loadHlsJs() {
    if (typeof Hls !== 'undefined') return Promise.resolve(true);
    return new Promise(resolve => {
      const s = document.createElement('script');
      s.src = HLS_CDN;
      s.onload  = () => resolve(true);
      s.onerror = () => { setDebug('CDN script failed to load'); resolve(false); };
      document.head.appendChild(s);
      setTimeout(() => resolve(typeof Hls !== 'undefined'), 10000);
    });
  }

  /* ── Instant Autoplay with Sound + Graceful Browser Autoplay Fallback ── */
  const unmuteBanner = document.getElementById('unmute-banner');
  function hideUnmuteBanner() { unmuteBanner.classList.remove('show'); }
  function unmuteNow() {
    video.muted = false;
    if (video.volume === 0) { video.volume = 1; document.getElementById('vol').value = '1'; }
    document.getElementById('btn-mute').textContent = '🔊';
    hideUnmuteBanner();
    video.play().catch(() => {});
  }
  async function attemptAutoplay() {
    // 1. Try immediate unmuted playback first
    video.muted = false;
    document.getElementById('btn-mute').textContent = '🔊';
    try {
      await video.play();
      hideUnmuteBanner();
      return;
    } catch {
      // 2. Browser blocked unmuted autoplay (no gesture yet) — start muted IMMEDIATELY
      //    so video never freezes on frame 0, and show one-click unmute pill
      video.muted = true;
      document.getElementById('btn-mute').textContent = '🔇';
      unmuteBanner.classList.add('show');
      try { await video.play(); } catch {}
    }
  }
  // Automatically unmute on the user's very first interaction anywhere in the tab
  function onFirstUserGesture() {
    if (unmuteBanner.classList.contains('show')) unmuteNow();
  }
  window.addEventListener('pointerdown', onFirstUserGesture, { passive: true });
  window.addEventListener('keydown', onFirstUserGesture, { passive: true });

  /* ── Main init / retry ───────────────────────────── */
  async function initPlayer() {
    clearTimeout(retryTimer);
    playing = false;
    setState('loading');

    // Safari / Apple WebKit supports native HLS directly — start immediately without waiting on CDN
    if (video.canPlayType('application/vnd.apple.mpegurl')) {
      startNative();
      return;
    }

    const ok = await loadHlsJs();

    if (ok && typeof Hls !== 'undefined' && Hls.isSupported()) {
      startWithHlsJs();
    } else {
      setState('error', 'hls.js failed to load from CDN and this browser does not support native HLS. Please use Chrome, Firefox, or Safari and ensure you have internet access.');
    }
  }

  function startWithHlsJs() {
    if (hls) { hls.destroy(); hls = null; }

    hls = new Hls({
      enableWorker: true,
      lowLatencyMode: false,
      liveSyncDurationCount: 2,
      liveMaxLatencyDurationCount: 6,
      backBufferLength: 30,
      maxBufferLength: 30,
      manifestLoadingTimeOut: 6000,
      manifestLoadingMaxRetry: 4,
      manifestLoadingRetryDelay: 350,
      levelLoadingTimeOut: 6000,
      levelLoadingMaxRetry: 4,
      fragLoadingMaxRetry: 4,
    });

    hls.loadSource(STREAM);
    hls.attachMedia(video);

    hls.on(Hls.Events.MANIFEST_PARSED, () => {
      retryCount = 0;
      setState('live');
      attemptAutoplay();
    });

    hls.on(Hls.Events.ERROR, (_, d) => {
      console.warn('[hls]', d.type, d.details, d.fatal, d);
      if (!d.fatal) return;

      setDebug(d.type + ' / ' + d.details);

      if (d.type === Hls.ErrorTypes.NETWORK_ERROR) {
        // Stream not ready yet or restarting for next program — reset playing flag and reconnect
        playing = false;
        retryCount++;
        const delay = Math.min(1200 * retryCount, 5000);
        const secs  = (delay / 1000).toFixed(1);
        setState('waiting', `Reconnecting to live stream in ${secs}s (attempt ${retryCount})...`);
        clearTimeout(retryTimer);
        retryTimer = setTimeout(() => {
          initPlayer();
        }, delay);
      } else if (d.type === Hls.ErrorTypes.MEDIA_ERROR && retryCount < 4) {
        // Try built-in media recovery first
        retryCount++;
        setDebug('media error — attempting recovery ' + retryCount);
        hls.recoverMediaError();
      } else {
        // Fatal non-recoverable: bad codec, DRM, etc.
        playing = false;
        setState('error', 'A fatal media error occurred. If you are using the Passthrough quality preset, try switching to Standard — some codecs (H.265, AV1) are not supported in all browsers.');
      }
    });

    document.getElementById('qlabel').textContent = 'HLS · hls.js';
  }

  function startNative() {
    video.src = STREAM;
    video.addEventListener('loadedmetadata', () => {
      retryCount = 0;
      setState('live');
      attemptAutoplay();
    }, { once: true });
    video.addEventListener('error', () => {
      retryCount++;
      const delay = Math.min(1500 * retryCount, 8000);
      setState('waiting', `Stream not detected — retrying in ${(delay/1000).toFixed(1)}s.`);
      retryTimer = setTimeout(() => initPlayer(), delay);
    }, { once: true });
    document.getElementById('qlabel').textContent = 'HLS · native';
  }

  function manualRetry() { retryCount = 0; initPlayer(); }

  /* ── Controls, Overlay Visibility, Language & Subtitles ─── */
  const videoWrap = document.getElementById('video-wrap');
  let hideUiTimer = null;
  let activeSubId = null;

  function showControls(persist) {
    videoWrap.classList.add('ui-visible');
    videoWrap.classList.remove('cursor-hidden');
    clearTimeout(hideUiTimer);
    if (!persist && !video.paused && !anyMenuOpen()) {
      hideUiTimer = setTimeout(() => {
        if (!anyMenuOpen() && !video.paused) {
          videoWrap.classList.remove('ui-visible');
          videoWrap.classList.add('cursor-hidden');
        }
      }, 5000);
    }
  }
  function anyMenuOpen() {
    return document.querySelectorAll('.popup-menu.open').length > 0;
  }
  function closeMenus() {
    document.querySelectorAll('.popup-menu.open').forEach(m => m.classList.remove('open'));
  }
  function toggleMenu(id, ev) {
    ev.stopPropagation();
    const target = document.getElementById(id);
    const wasOpen = target.classList.contains('open');
    closeMenus();
    if (!wasOpen) {
      target.classList.add('open');
      showControls(true);
    } else {
      showControls(false);
    }
  }
  videoWrap.addEventListener('mousemove', () => showControls(false));
  videoWrap.addEventListener('touchstart', () => showControls(false), { passive: true });
  // Clicking on the video (outside the overlay/controls) hides the overlay immediately
  video.addEventListener('click', () => {
    if (anyMenuOpen()) { closeMenus(); return; }
    if (videoWrap.classList.contains('ui-visible')) {
      clearTimeout(hideUiTimer);
      videoWrap.classList.remove('ui-visible');
    } else {
      showControls(false);
    }
  });
  document.addEventListener('click', (e) => {
    if (!e.target.closest('.menu-wrap')) closeMenus();
    if (!e.target.closest('#overlay') && !e.target.closest('#unmute-banner') && e.target !== video) {
      clearTimeout(hideUiTimer);
      videoWrap.classList.remove('ui-visible');
    }
  });

  function applySubtitleStyle(st) {
    if (!st) return;
    let tag = document.getElementById('sub-style-tag');
    if (!tag) {
      tag = document.createElement('style');
      tag.id = 'sub-style-tag';
      document.head.appendChild(tag);
    }
    const sizeMap = { small: '0.85em', medium: '1.1em', large: '1.45em', xl: '1.85em' };
    const fs = sizeMap[st.size] || '1.1em';
    const color = st.color || '#fde047';
    const bg = st.bg_enabled !== false ? 'rgba(0,0,0,0.82)' : 'transparent';
    const shadow = st.bg_enabled !== false
      ? '0 1px 4px rgba(0,0,0,0.9)'
      : '0 2px 6px #000, 0 0 12px #000, 1px 1px 2px #000, -1px -1px 2px #000';
    tag.textContent = `video::cue { font-size: ${fs}; color: ${color}; background: ${bg}; text-shadow: ${shadow}; }`;

    // Apply cue vertical line position for active text tracks
    const lineVal = st.position === 'top' ? 2 : (st.position === 'lower_mid' ? 78 : -2);
    for (let i = 0; i < video.textTracks.length; i++) {
      const cues = video.textTracks[i].cues;
      if (!cues) continue;
      for (let j = 0; j < cues.length; j++) {
        try { cues[j].line = lineVal; } catch {}
      }
    }
  }
  video.addEventListener('play',  () => { document.getElementById('btn-play').textContent = '⏸ Pause'; showControls(false); });
  video.addEventListener('pause', () => { document.getElementById('btn-play').textContent = '▶ Play';  showControls(true); });

  function togglePlay() {
    if (video.paused) video.play().catch(() => {});
    else video.pause();
  }
  function syncLive() {
    if (hls && hls.liveSyncPosition) {
      video.currentTime = hls.liveSyncPosition;
      video.play().catch(() => {});
    } else if (video.seekable && video.seekable.length > 0) {
      video.currentTime = video.seekable.end(video.seekable.length - 1);
      video.play().catch(() => {});
    } else {
      manualRetry();
    }
  }
  function toggleMute() {
    video.muted = !video.muted;
    document.getElementById('btn-mute').textContent = video.muted ? '🔇' : '🔊';
  }
  function setVol(v) {
    video.volume = parseFloat(v);
    video.muted = (parseFloat(v) === 0);
    document.getElementById('btn-mute').textContent = parseFloat(v) === 0 ? '🔇' : '🔊';
  }
  function toggleFs() {
    if (!document.fullscreenElement && !document.webkitFullscreenElement)
      (videoWrap.requestFullscreen || videoWrap.webkitRequestFullscreen).call(videoWrap);
    else
      (document.exitFullscreen || document.webkitExitFullscreen).call(document);
  }

  function renderAudioMenu(d) {
    const list = document.getElementById('audio-menu-list');
    const btn  = document.getElementById('btn-audio');
    const tracks = (d && Array.isArray(d.audio_tracks) && d.audio_tracks.length > 0)
      ? d.audio_tracks
      : [{ index: 0, label: 'Original Audio', lang: '' }];
    const activeIdx = (d && typeof d.active_audio_track === 'number') ? d.active_audio_track : 0;
    const activeTrack = tracks.find(t => t.index === activeIdx) || tracks[0];
    btn.textContent = activeTrack && activeTrack.lang && activeTrack.lang !== 'und'
      ? '🌐 ' + activeTrack.lang.toUpperCase()
      : '🌐 Audio';
    btn.classList.toggle('active', tracks.length > 1);
    list.replaceChildren();
    tracks.forEach(t => {
      const sel = t.index === activeIdx;
      const itemBtn = document.createElement('button');
      itemBtn.className = 'menu-opt' + (sel ? ' selected' : '');
      const lbl = document.createElement('span');
      lbl.textContent = String(t.label ?? '');
      const chk = document.createElement('span');
      chk.textContent = sel ? '✓' : '';
      itemBtn.append(lbl, chk);
      itemBtn.addEventListener('click', () => selectAudioTrack(Number(t.index)));
      list.appendChild(itemBtn);
    });
  }

  async function selectAudioTrack(idx) {
    closeMenus();
    try {
      setState('loading', 'Switching audio language…');
      const r = await fetch(`${AUDIO_API}?track=${encodeURIComponent(idx)}`, {
        method: 'POST',
        headers: { 'X-Szklana-Action': 'switch-audio' },
        cache: 'no-store',
      });
      if (r.ok) {
        setTimeout(() => { fetchInfo(); initPlayer(); }, 900);
      } else {
        setState('live');
      }
    } catch {
      setState('live');
    }
  }

  function renderSubtitleMenu(d) {
    const list = document.getElementById('subs-menu-list');
    const btn  = document.getElementById('btn-subs');
    const subs = (d && Array.isArray(d.subtitles)) ? d.subtitles : [];
    const activeSub = subs.find(s => s.id === activeSubId) || null;
    if (activeSubId && !activeSub) {
      selectSubtitle(null);
    }
    btn.textContent = activeSub ? ('💬 ' + activeSub.lang.toUpperCase()) : '💬 Subtitles';
    btn.classList.toggle('active', !!activeSub);

    list.replaceChildren();
    const offBtn = document.createElement('button');
    offBtn.className = 'menu-opt' + (!activeSub ? ' selected' : '');
    const offLbl = document.createElement('span');
    offLbl.textContent = 'Off';
    const offChk = document.createElement('span');
    offChk.textContent = !activeSub ? '✓' : '';
    offBtn.append(offLbl, offChk);
    offBtn.addEventListener('click', () => selectSubtitle(null));
    list.appendChild(offBtn);

    if (subs.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'menu-empty';
      empty.textContent = 'No subtitles available';
      list.appendChild(empty);
    } else {
      subs.forEach(s => {
        const sel = s.id === activeSubId;
        const itemBtn = document.createElement('button');
        itemBtn.className = 'menu-opt' + (sel ? ' selected' : '');
        const lbl = document.createElement('span');
        lbl.textContent = String(s.label ?? '');
        const chk = document.createElement('span');
        chk.textContent = sel ? '✓' : '';
        itemBtn.append(lbl, chk);
        itemBtn.addEventListener('click', () => selectSubtitle(s.id));
        list.appendChild(itemBtn);
      });
    }
  }

  function selectSubtitle(subId) {
    activeSubId = subId || null;
    closeMenus();
    // Remove existing track elements
    video.querySelectorAll('track').forEach(t => t.remove());
    if (activeSubId) {
      const tr = document.createElement('track');
      tr.kind = 'subtitles';
      tr.label = 'Subtitles';
      tr.src = `${SUB_API}?id=${encodeURIComponent(activeSubId)}&t=${Date.now()}`;
      tr.default = true;
      video.appendChild(tr);
      tr.addEventListener('load', () => {
        if (video.textTracks && video.textTracks.length > 0) {
          video.textTracks[0].mode = 'showing';
          if (nowPlaying && nowPlaying.sub_style) applySubtitleStyle(nowPlaying.sub_style);
        }
      });
      setTimeout(() => {
        for (let i = 0; i < video.textTracks.length; i++) {
          video.textTracks[i].mode = 'showing';
        }
      }, 150);
    }
    renderSubtitleMenu(nowPlaying);
  }

  /* ── Now-playing info ────────────────────────────── */
  let nowPlaying = null;

  function escapeHtml(str) {
    return String(str ?? '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  async function fetchInfo() {
    try {
      const r = await fetch(API, { cache: 'no-store' });
      if (!r.ok) return;
      const d = await r.json();
      const streamChanged = nowPlaying && d.started_at && nowPlaying.started_at && d.started_at !== nowPlaying.started_at;
      nowPlaying = d;
      if (streamChanged) {
        // Program or audio track restarted on backend — seamlessly reattach player to new stream
        retryCount = 0;
        initPlayer();
      }

      // Title
      document.getElementById('ov-title').textContent = d.title || '—';

      // Director
      const dirEl = document.getElementById('ov-dir');
      dirEl.textContent = d.director ? 'Dir. ' + d.director : '';
      dirEl.style.display = d.director ? '' : 'none';

      // Synopsis
      const synEl = document.getElementById('ov-synopsis');
      synEl.textContent = (d.synopsis && d.synopsis !== 'Scanned local content') ? d.synopsis : '';
      synEl.style.display = synEl.textContent ? '' : 'none';

      // Badges
      const badgesEl = document.getElementById('ov-badges');
      badgesEl.innerHTML = [
        d.media_type ? `<span class="badge badge-type">${escapeHtml(d.media_type)}</span>` : '',
        d.year       ? `<span class="badge badge-year">${escapeHtml(d.year)}</span>` : '',
      ].join('');

      // Poster
      const posterEl = document.getElementById('ov-poster');
      const posterImg = document.getElementById('ov-poster-img');
      if (d.poster_url) {
        posterImg.src = d.poster_url;
        posterImg.onload = () => posterEl.classList.add('visible');
        posterImg.onerror = () => posterEl.classList.remove('visible');
      } else {
        posterEl.classList.remove('visible');
      }

      // Info bar
      document.getElementById('on-now').textContent = '▶ ' + (d.title || 'Live broadcast');
      document.getElementById('next-up').innerHTML  = d.next_title
        ? 'Up next: <span>' + escapeHtml(d.next_title) + (d.next_year ? ' (' + escapeHtml(d.next_year) + ')' : '') + '</span>'
        : '';

      // Language, Subtitle menus, Subtitle Style, UI Locale & Intro Card content
      const isFr = d.app_lang === 'fr';
      document.getElementById('unmute-title').textContent = isFr ? "Cliquez n'importe où pour activer le son" : 'Click anywhere to enable sound';
      document.getElementById('unmute-sub').textContent   = isFr ? "Touchez l'écran ou appuyez sur une touche" : 'Tap or press any key to unmute';
      document.getElementById('btn-sync').textContent     = isFr ? '↻ Direct' : '↻ Live';
      document.getElementById('btn-fs').textContent       = isFr ? '⛶ Plein écran' : '⛶ Fullscreen';
      document.getElementById('btn-play').textContent     = video.paused ? (isFr ? '▶ Lecture' : '▶ Play') : '⏸ Pause';

      renderAudioMenu(d);
      renderSubtitleMenu(d);
      if (d.sub_style) applySubtitleStyle(d.sub_style);

      const kicker = [isFr ? 'EN COURS' : 'NOW PLAYING', d.year ? String(d.year) : '', d.director ? ((isFr ? 'Réal. ' : 'Dir. ') + d.director) : ''].filter(Boolean).join(' · ');
      document.getElementById('intro-kicker').textContent = kicker;
      document.getElementById('intro-title').textContent = d.title || '';
      const introDesc = (d.synopsis && d.synopsis !== 'Scanned local content') ? d.synopsis : '';
      const introDescEl = document.getElementById('intro-desc');
      introDescEl.textContent = introDesc;
      introDescEl.style.display = introDesc ? '' : 'none';
    } catch {}
  }

  // Show controls initially so buttons are immediately visible
  showControls(false);

  // Update 2-minute movie intro card every second (no remaining-time bar)
  function updateProgress() {
    if (!nowPlaying || !nowPlaying.duration || nowPlaying.duration <= 0) {
      document.getElementById('intro-card').classList.remove('show');
      return;
    }
    const elapsed = (Date.now() / 1000) - nowPlaying.started_at + nowPlaying.position;
    const introEl = document.getElementById('intro-card');
    if (nowPlaying.title && elapsed >= 0 && elapsed < 120) {
      introEl.classList.add('show');
    } else {
      introEl.classList.remove('show');
    }
  }

  /* ── Clock ───────────────────────────────────────── */
  function tick() {
    document.getElementById('clock').textContent =
      new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
  }

  initPlayer();
  fetchInfo();
  setInterval(fetchInfo, 30000);
  setInterval(() => { tick(); updateProgress(); }, 1000);
  tick();
</script>
</body>
</html>"##;
                    let bytes = html.as_bytes();
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\n\
                         Access-Control-Allow-Origin: {}\r\n\
                         Vary: Origin\r\n\
                         X-Content-Type-Options: nosniff\r\n\
                         Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; media-src 'self' blob:; connect-src 'self'; frame-ancestors 'self';\r\n\
                         Content-Type: text/html; charset=utf-8\r\n\
                         Content-Length: {}\r\n\
                         Cache-Control: no-cache\r\n\
                         Connection: close\r\n\r\n",
                        cors_origin, bytes.len()
                    );
                    let _ = stream.write_all(headers.as_bytes());
                    if !is_head { let _ = stream.write_all(bytes); }
                    return;
                }

                // Endpoint P2: /api/now-playing — returns current programme as JSON
                if path == "/api/now-playing" {
                    let json = get_now_playing_json();
                    let bytes = json.as_bytes();
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\n\
                         Access-Control-Allow-Origin: {}\r\n\
                         Vary: Origin\r\n\
                         Content-Type: application/json\r\n\
                         Content-Length: {}\r\n\
                         Cache-Control: no-cache\r\n\
                         Connection: close\r\n\r\n",
                        cors_origin, bytes.len()
                    );
                    let _ = stream.write_all(headers.as_bytes());
                    if !is_head { let _ = stream.write_all(bytes); }
                    return;
                }

                // Endpoint P3: /api/poster?path=<url-encoded-path> — serves cached poster images strictly inside posters_dir
                if path == "/api/poster" {
                    let file_path_opt = raw_path.split('?').nth(1).and_then(|qs| {
                        qs.split('&').find_map(|kv| {
                            let mut parts = kv.splitn(2, '=');
                            if parts.next() == Some("path") {
                                parts.next().map(percent_decode_simple)
                            } else {
                                None
                            }
                        })
                    });
                    let validated_opt = file_path_opt
                        .and_then(|p| validate_poster_path(&p, &posters_dir));
                    match validated_opt.and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))) {
                        Some((fp, bytes)) => {
                            let lower = fp.to_string_lossy().to_lowercase();
                            let mime = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "image/jpeg" }
                                else if lower.ends_with(".png") { "image/png" }
                                else if lower.ends_with(".webp") { "image/webp" }
                                else { "image/jpeg" };
                            let headers = format!(
                                "HTTP/1.1 200 OK\r\n\
                                 Access-Control-Allow-Origin: {}\r\n\
                                 Vary: Origin\r\n\
                                 Content-Type: {}\r\n\
                                 Content-Length: {}\r\n\
                                 Cache-Control: public, max-age=3600\r\n\
                                 Connection: close\r\n\r\n",
                                cors_origin, mime, bytes.len()
                            );
                            let _ = stream.write_all(headers.as_bytes());
                            if !is_head { let _ = stream.write_all(&bytes); }
                        }
                        None => {
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        }
                    }
                    return;
                }

                // Endpoint P4: /api/subtitle?id=<sub_id> — serves active item's subtitle as time-shifted WebVTT
                if path == "/api/subtitle" {
                    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(50)));
                    let sub_id_opt = raw_path.split('?').nth(1).and_then(|qs| {
                        qs.split('&').find_map(|kv| {
                            let mut parts = kv.splitn(2, '=');
                            if parts.next() == Some("id") {
                                parts.next().map(percent_decode_simple)
                            } else {
                                None
                            }
                        })
                    });
                    let sub_path_opt = sub_id_opt.and_then(|id| {
                        now_playing_sub_paths().lock().ok().and_then(|m| m.get(&id).cloned())
                    });
                    let offset_sec = now_playing_global()
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|info| info.position))
                        .unwrap_or(0.0);
                    let raw_sub_opt: Option<String> = sub_path_opt.and_then(|p| {
                        if let Some(rest) = p.strip_prefix("embedded::") {
                            let mut parts = rest.splitn(2, "::");
                            let idx = parts.next()?.parse::<usize>().ok()?;
                            let vid_path = parts.next()?.to_string();
                            tauri::async_runtime::block_on(extract_embedded_subtitle_cached(&vid_path, idx)).ok()
                        } else {
                            read_subtitle_file_tolerant(std::path::Path::new(&p)).ok()
                        }
                    });
                    match raw_sub_opt {
                        Some(raw_sub) => {
                            let vtt = srt_to_webvtt_shifted(&raw_sub, offset_sec);
                            let bytes = vtt.as_bytes();
                            let headers = format!(
                                "HTTP/1.1 200 OK\r\n\
                                 Access-Control-Allow-Origin: {}\r\n\
                                 Vary: Origin\r\n\
                                 Content-Type: text/vtt; charset=utf-8\r\n\
                                 Content-Length: {}\r\n\
                                 Cache-Control: no-cache\r\n\
                                 Connection: close\r\n\r\n",
                                cors_origin, bytes.len()
                            );
                            let _ = stream.write_all(headers.as_bytes());
                            if !is_head { let _ = stream.write_all(bytes); }
                        }
                        None => {
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        }
                    }
                    return;
                }

                // Endpoint P5: POST /api/switch-audio?track=<index> — restarts live HLS transcode on selected audio track
                if path == "/api/switch-audio" {
                    if method != "POST" {
                        let _ = stream.write_all(
                            b"HTTP/1.1 405 Method Not Allowed\r\nAllow: POST, OPTIONS\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    }
                    let has_action_hdr = extract_http_header(&req, "X-Szklana-Action")
                        .map(|v| v.eq_ignore_ascii_case("switch-audio"))
                        .unwrap_or(false);
                    if !is_trusted_player_origin(&req) || !has_action_hdr {
                        let _ = stream.write_all(
                            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    }
                    let track_opt = raw_path.split('?').nth(1).and_then(|qs| {
                        qs.split('&').find_map(|kv| {
                            let mut parts = kv.splitn(2, '=');
                            if parts.next() == Some("track") {
                                parts.next().and_then(|v| v.parse::<usize>().ok())
                            } else {
                                None
                            }
                        })
                    });
                    let info_opt = now_playing_global().lock().ok().and_then(|g| g.clone());
                    let handle_opt = player_app_handle().lock().ok().and_then(|h| h.clone());
                    if let (Some(track_idx), Some(info), Some(app_h)) = (track_opt, info_opt, handle_opt) {
                        if !info.audio_tracks.is_empty() && track_idx >= info.audio_tracks.len() {
                            let _ = stream.write_all(
                                b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                            return;
                        }
                        let now_ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs_f64())
                            .unwrap_or(0.0);
                        let elapsed = (now_ts - info.started_at + info.position).max(0.0);
                        let fpath = info.file_path.clone();
                        let ch_id = info.channel_id.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = app_h.state::<TranscoderState>();
                            let _ = start_transcode(
                                app_h.clone(),
                                state,
                                fpath,
                                elapsed,
                                Some(track_idx),
                                Some(ch_id),
                                Some(true),
                            ).await;
                        });
                        let body = format!(r#"{{"ok":true,"track":{}}}"#, track_idx);
                        let headers = format!(
                            "HTTP/1.1 200 OK\r\n\
                             Access-Control-Allow-Origin: {}\r\n\
                             Vary: Origin\r\n\
                             Content-Type: application/json\r\n\
                             Content-Length: {}\r\n\
                             Cache-Control: no-cache\r\n\
                             Connection: close\r\n\r\n",
                            cors_origin, body.len()
                        );
                        let _ = stream.write_all(headers.as_bytes());
                        if !is_head { let _ = stream.write_all(body.as_bytes()); }
                    } else {
                        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    }
                    return;
                }

                // Endpoint 0: HLS Manifest (.m3u8) Proxy with path cleanup
                if path.ends_with(".m3u8") {
                    let file_path = hls_dir.join("stream.m3u8");
                    match std::fs::read_to_string(&file_path) {
                        Ok(raw_m3u8) => {
                            let hls_dir_str = hls_dir.to_string_lossy().to_string();
                            let clean_m3u8 = raw_m3u8.replace(&hls_dir_str, "/hls");
                            let bytes = clean_m3u8.as_bytes();
                            let response_headers = format!(
                                "HTTP/1.1 200 OK\r\n\
                                 Access-Control-Allow-Origin: {}\r\n\
                                 Vary: Origin\r\n\
                                 Cache-Control: no-cache, no-store, must-revalidate\r\n\
                                 Content-Type: application/vnd.apple.mpegurl\r\n\
                                 Content-Length: {}\r\n\
                                 Connection: close\r\n\r\n",
                                cors_origin, bytes.len()
                            );
                            let _ = stream.write_all(response_headers.as_bytes());
                            if !is_head {
                                let _ = stream.write_all(bytes);
                            }
                        }
                        Err(_) => {
                            let response = format!(
                                "HTTP/1.1 503 Service Unavailable\r\n\
                                 Access-Control-Allow-Origin: {}\r\n\
                                 Vary: Origin\r\n\
                                 Retry-After: 1\r\n\
                                 Cache-Control: no-cache\r\n\
                                 Connection: close\r\n\r\n",
                                cors_origin
                            );
                            let _ = stream.write_all(response.as_bytes());
                        }
                    }
                    return;
                }

                // Endpoint 0.1: TS Video Segment Proxy (.ts) with canonical containment check
                if path.ends_with(".ts") {
                    let rel_filename = path.rsplit('/').next().unwrap_or("stream-00000.ts");
                    if rel_filename.contains("..") || rel_filename.contains('\\') || rel_filename.is_empty() {
                        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n");
                        return;
                    }
                    let candidate = hls_dir.join(rel_filename);
                    let safe_path = match (std::fs::canonicalize(&hls_dir), std::fs::canonicalize(&candidate)) {
                        (Ok(canon_dir), Ok(canon_file)) if canon_file.starts_with(&canon_dir) && canon_file.is_file() => canon_file,
                        _ => {
                            let response = format!(
                                "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: {}\r\nVary: Origin\r\nConnection: close\r\n\r\n",
                                cors_origin
                            );
                            let _ = stream.write_all(response.as_bytes());
                            return;
                        }
                    };

                    let mut seg_file = match std::fs::File::open(&safe_path) {
                        Ok(f) => f,
                        Err(_) => {
                            let response = format!(
                                "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: {}\r\nVary: Origin\r\nConnection: close\r\n\r\n",
                                cors_origin
                            );
                            let _ = stream.write_all(response.as_bytes());
                            return;
                        }
                    };
                    let seg_len = seg_file.metadata().map(|m| m.len()).unwrap_or(0);
                    if seg_len == 0 {
                        let response = format!(
                            "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: {}\r\nVary: Origin\r\nConnection: close\r\n\r\n",
                            cors_origin
                        );
                        let _ = stream.write_all(response.as_bytes());
                        return;
                    }

                    let response_headers = format!(
                        "HTTP/1.1 200 OK\r\n\
                         Access-Control-Allow-Origin: {}\r\n\
                         Vary: Origin\r\n\
                         X-Content-Type-Options: nosniff\r\n\
                         Cache-Control: no-cache, no-store, must-revalidate\r\n\
                         Content-Type: video/mp2t\r\n\
                         Content-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        cors_origin, seg_len
                    );

                    let _ = stream.write_all(response_headers.as_bytes());
                    if !is_head {
                        // Stream in 64 KB chunks instead of loading entire 2-6 MB .ts segment into RAM
                        let mut chunk_buf = [0u8; 65536];
                        while let Ok(n) = seg_file.read(&mut chunk_buf) {
                            if n == 0 { break; }
                            if stream.write_all(&chunk_buf[..n]).is_err() { break; }
                        }
                    }
                    return;
                }

                // Endpoint 1: Direct Local Media File Proxy with safe HTTP Byte-Range support
                // Strictly restricted to canonical regular files registered in SQLite `media_files`.
                if path == "/media_file" {
                    let target_path_opt = raw_path.split('?').nth(1).and_then(|qs| {
                        qs.split('&').find_map(|kv| {
                            let mut parts = kv.splitn(2, '=');
                            if parts.next() == Some("path") {
                                parts.next().map(percent_decode_simple)
                            } else {
                                None
                            }
                        })
                    });
                    const DIRECT_MEDIA_EXTS: &[&str] = &[
                        "mkv", "mp4", "m4v", "mov", "avi", "webm", "mp3", "aac", "wav", "flac", "m4a",
                    ];
                    let (canonical_path, ext) = match target_path_opt
                        .and_then(|p| validate_registered_media_file(&p, DIRECT_MEDIA_EXTS))
                    {
                        Some(v) => v,
                        None => {
                            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            return;
                        }
                    };
                    let mut file = match std::fs::File::open(&canonical_path) {
                        Ok(f) => f,
                        Err(_) => {
                            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                            return;
                        }
                    };

                    let file_size = file.metadata().map(|m| m.len()).unwrap_or(0);
                    let mime = match ext.as_str() {
                        "mkv" => "video/x-matroska",
                        "mp4" | "m4v" => "video/mp4",
                        "mov" => "video/quicktime",
                        "avi" => "video/x-msvideo",
                        "webm" => "video/webm",
                        "ts" => "video/MP2T",
                        _ => "application/octet-stream",
                    };

                    let parsed_range = match parse_byte_range(&req, file_size) {
                        Ok(r) => r,
                        Err(()) => {
                            let response = format!(
                                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nConnection: close\r\n\r\n",
                                file_size
                            );
                            let _ = stream.write_all(response.as_bytes());
                            return;
                        }
                    };

                    let (range_start, range_end, is_range) = match parsed_range {
                        Some((s, e)) => (s, e, true),
                        None => (0, file_size.saturating_sub(1), false),
                    };

                    if file.seek(std::io::SeekFrom::Start(range_start)).is_err() {
                        return;
                    }

                    let content_length = if file_size > 0 { range_end - range_start + 1 } else { 0 };
                    let response_headers = if is_range {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\n\
                             Access-Control-Allow-Origin: {}\r\n\
                             Vary: Origin\r\n\
                             Accept-Ranges: bytes\r\n\
                             Content-Range: bytes {}-{}/{}\r\n\
                             Content-Type: {}\r\n\
                             Content-Length: {}\r\n\
                             Connection: close\r\n\r\n",
                            cors_origin, range_start, range_end, file_size, mime, content_length
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\n\
                             Access-Control-Allow-Origin: {}\r\n\
                             Vary: Origin\r\n\
                             Accept-Ranges: bytes\r\n\
                             Content-Type: {}\r\n\
                             Content-Length: {}\r\n\
                             Connection: close\r\n\r\n",
                            cors_origin, mime, file_size
                        )
                    };

                    if stream.write_all(response_headers.as_bytes()).is_err() {
                        return;
                    }

                    if !is_head {
                        let mut buf = [0u8; 65536];
                        let mut remaining = content_length;
                        while remaining > 0 {
                            let to_read = std::cmp::min(remaining, buf.len() as u64) as usize;
                            let n = match file.read(&mut buf[..to_read]) {
                                Ok(0) => break,
                                Ok(n) => n,
                                Err(_) => break,
                            };
                            if stream.write_all(&buf[..n]).is_err() {
                                break;
                            }
                            remaining -= n as u64;
                        }
                    }
                    return;
                }

                // All other routes are rejected (no generic filesystem fallback — prevents path traversal)
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            });
        }
    });
}

#[tauri::command]
pub async fn open_tv_window(app_handle: tauri::AppHandle, channel_id: Option<String>) -> Result<(), String> {
    info!("Request to open TV client window (channel={:?})", channel_id);
    let ch = channel_id.unwrap_or_else(|| "chan_default".to_string());
    
    // Check if the window already exists, if so bring it to focus and notify channel
    if let Some(win) = app_handle.get_webview_window("tv-client") {
        let _ = win.show();
        let _ = win.set_focus();
        let _ = app_handle.emit("tv-channel-changed", &ch);
        return Ok(());
    }

    // Build and spawn a new window pointing to the TV client query path
    let url = format!("/?view=tv&channel={}", url_encode(&ch));
    let _window = tauri::WebviewWindowBuilder::new(
        &app_handle,
        "tv-client",
        tauri::WebviewUrl::App(url.into())
    )
    .title("Szklana Skryznka - Live TV")
    .inner_size(960.0, 540.0)
    .resizable(true)
    .build()
    .map_err(|e| format!("Failed to create TV window: {}", e))?;

    Ok(())
}

#[tauri::command]
pub async fn get_video_quality_score(
    pool: DbState<'_>,
    file_path: String,
) -> Result<crate::models::VideoQualityScore, String> {
    // Include stored Phase 2 visual/loudness metrics when available so Inspector VQS matches Library badge
    let stored: Option<(Option<f64>, Option<f64>)> = sqlx::query_as(
        "SELECT vmaf_score, ebur128_loudness FROM media_files WHERE file_path = $1 LIMIT 1"
    )
    .bind(&file_path)
    .fetch_optional(&*pool)
    .await
    .unwrap_or(None);

    let (vmaf, loudness) = stored.unwrap_or((None, None));
    crate::media_engine::compute_video_quality_score(&file_path, vmaf, loudness).await
}

#[tauri::command]
pub async fn open_media(path: String) -> Result<crate::models::UniversalMediaInfo, String> {
    crate::media_engine::probe_universal_media(&path).await
}

#[tauri::command]
pub async fn read_media_metadata(path: String) -> Result<crate::models::MediaFileMetadata, String> {
    let info = crate::media_engine::probe_universal_media(&path).await?;
    Ok(info.metadata)
}

#[tauri::command]
pub async fn list_media_streams(path: String) -> Result<serde_json::Value, String> {
    let info = crate::media_engine::probe_universal_media(&path).await?;
    Ok(serde_json::json!({
        "video": info.video_streams,
        "audio": info.audio_streams,
        "subtitle": info.subtitle_streams,
    }))
}

#[tauri::command]
pub async fn extract_media_thumbnail(path: String, timestamp: f64) -> Result<String, String> {
    crate::media_engine::extract_thumbnail_frame(&path, timestamp).await
}

// ─────────────────────────────────────────────────────────────────────────────
// WATCHLIST COMMANDS (suggestion watchlist — tracks movies from the all_movies
// reference DB that the user wants to acquire for their library)
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn add_to_suggestion_watchlist(
    pool: DbState<'_>,
    all_movie_id: String,
    title: String,
    year: Option<i32>,
    director: Option<String>,
    synopsis: Option<String>,
    rating: Option<f64>,
    poster_path: Option<String>,
) -> Result<String, String> {
    let id = format!("sw_{}", uuid::Uuid::new_v4().to_string().replace('-', ""));
    sqlx::query(
        "INSERT OR IGNORE INTO suggestion_watchlists \
         (id, all_movie_id, title, year, director, synopsis, rating, poster_path) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
    )
    .bind(&id)
    .bind(&all_movie_id)
    .bind(&title)
    .bind(year)
    .bind(&director)
    .bind(&synopsis)
    .bind(rating)
    .bind(&poster_path)
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command]
pub async fn get_suggestion_watchlist(pool: DbState<'_>) -> Result<Vec<serde_json::Value>, String> {
    let rows = sqlx::query(
        "SELECT id, all_movie_id, title, year, director, synopsis, rating, poster_path, added_at \
         FROM suggestion_watchlists ORDER BY added_at DESC"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let results = rows.iter().map(|row| {
        serde_json::json!({
            "id": row.get::<String, _>("id"),
            "all_movie_id": row.get::<String, _>("all_movie_id"),
            "title": row.get::<String, _>("title"),
            "year": row.get::<Option<i32>, _>("year"),
            "director": row.get::<Option<String>, _>("director"),
            "synopsis": row.get::<Option<String>, _>("synopsis"),
            "rating": row.get::<Option<f64>, _>("rating"),
            "poster_path": row.get::<Option<String>, _>("poster_path"),
            "added_at": row.get::<String, _>("added_at"),
        })
    }).collect();
    Ok(results)
}

#[tauri::command]
pub async fn remove_from_suggestion_watchlist(pool: DbState<'_>, id: String) -> Result<(), String> {
    sqlx::query("DELETE FROM suggestion_watchlists WHERE id = $1")
        .bind(&id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// CHANNEL MANAGEMENT COMMANDS
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn create_channel(
    pool: DbState<'_>,
    name: String,
    profile_name: String,
) -> Result<Channel, String> {
    let id = format!("chan_{}", uuid::Uuid::new_v4().to_string().replace('-', "").chars().take(12).collect::<String>());
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO channels (id, name, logo_path, profile_name, created_at, updated_at) \
         VALUES ($1, $2, '', $3, $4, $4)"
    )
    .bind(&id)
    .bind(&name)
    .bind(&profile_name)
    .bind(&now)
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    Ok(Channel {
        id,
        name,
        logo_path: None,
        profile_name: Some(profile_name),
        created_at: now.clone(),
        updated_at: now,
    })
}

#[tauri::command]
pub async fn delete_channel(pool: DbState<'_>, channel_id: String) -> Result<(), String> {
    // Protect the default channel
    if channel_id == "chan_default" {
        return Err("Cannot delete the default channel.".to_string());
    }
    sqlx::query("DELETE FROM channels WHERE id = $1")
        .bind(&channel_id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// PLAYBACK HISTORY COMMAND
// ─────────────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_playback_history(pool: DbState<'_>, limit: Option<i64>) -> Result<Vec<serde_json::Value>, String> {
    let lim = limit.unwrap_or(100).clamp(1, 500);
    let rows = sqlx::query(
        "SELECT ph.id, ph.channel_id, ph.media_item_id, ph.aired_at, ph.duration_aired, \
                mi.title, mi.year, mi.poster_path, mi.media_type, ch.name as channel_name \
         FROM playback_history ph \
         JOIN media_items mi ON mi.id = ph.media_item_id \
         JOIN channels ch ON ch.id = ph.channel_id \
         ORDER BY ph.aired_at DESC \
         LIMIT $1"
    )
    .bind(lim)
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let results = rows.iter().map(|row| {
        serde_json::json!({
            "id": row.get::<String, _>("id"),
            "channel_id": row.get::<String, _>("channel_id"),
            "channel_name": row.get::<String, _>("channel_name"),
            "media_item_id": row.get::<String, _>("media_item_id"),
            "title": row.get::<String, _>("title"),
            "year": row.get::<Option<i32>, _>("year"),
            "poster_path": row.get::<Option<String>, _>("poster_path"),
            "media_type": row.get::<String, _>("media_type"),
            "aired_at": row.get::<String, _>("aired_at"),
            "duration_aired": row.get::<i32, _>("duration_aired"),
        })
    }).collect();
    Ok(results)
}


// ═══════════════════════════════════════════════════════════════════════════════
// PHASE 2: SCHEDULE TEMPLATES
// ═══════════════════════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn get_schedule_templates(pool: DbState<'_>) -> Result<Vec<serde_json::Value>, String> {
    let templates = sqlx::query(
        "SELECT t.id, t.name, t.description, COUNT(te.id) as entry_count \
         FROM schedule_templates t \
         LEFT JOIN template_entries te ON te.template_id = t.id \
         GROUP BY t.id ORDER BY t.name ASC"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut results = vec![];
    for row in templates {
        let template_id: String = row.get("id");
        let entries = sqlx::query(
            "SELECT id, offset_seconds, duration_seconds, media_type_filter, genre_filter, is_filler \
             FROM template_entries WHERE template_id = $1 ORDER BY offset_seconds ASC"
        )
        .bind(&template_id)
        .fetch_all(&*pool)
        .await
        .unwrap_or_default();

        let entries_json: Vec<serde_json::Value> = entries.iter().map(|e| serde_json::json!({
            "id": e.get::<String, _>("id"),
            "offsetSeconds": e.get::<i64, _>("offset_seconds"),
            "durationSeconds": e.get::<i64, _>("duration_seconds"),
            "mediaTypeFilter": e.get::<Option<String>, _>("media_type_filter"),
            "genreFilter": e.get::<Option<String>, _>("genre_filter"),
            "isFiller": e.get::<i64, _>("is_filler") == 1,
        })).collect();

        results.push(serde_json::json!({
            "id": template_id,
            "name": row.get::<String, _>("name"),
            "description": row.get::<Option<String>, _>("description"),
            "entryCount": row.get::<i64, _>("entry_count"),
            "entries": entries_json,
        }));
    }
    Ok(results)
}

#[derive(Debug, Deserialize)]
pub struct TemplateEntryInput {
    pub offset_seconds: i64,
    pub duration_seconds: i64,
    pub media_type_filter: Option<String>,
    pub genre_filter: Option<String>,
    pub is_filler: bool,
}

#[tauri::command]
pub async fn create_schedule_template(
    pool: DbState<'_>,
    name: String,
    description: Option<String>,
    entries: Vec<TemplateEntryInput>,
) -> Result<String, String> {
    let template_id = format!("tmpl_{}", uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO schedule_templates (id, name, description) VALUES ($1, $2, $3)"
    )
    .bind(&template_id)
    .bind(&name)
    .bind(&description)
    .execute(&*pool)
    .await
    .map_err(|e| format!("Failed to create template: {}", e))?;

    for entry in &entries {
        let entry_id = format!("te_{}", uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO template_entries \
             (id, template_id, offset_seconds, duration_seconds, media_type_filter, genre_filter, is_filler) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)"
        )
        .bind(&entry_id)
        .bind(&template_id)
        .bind(entry.offset_seconds)
        .bind(entry.duration_seconds)
        .bind(&entry.media_type_filter)
        .bind(&entry.genre_filter)
        .bind(entry.is_filler as i32)
        .execute(&*pool)
        .await
        .map_err(|e| format!("Failed to insert entry: {}", e))?;
    }

    info!("Created schedule template '{}' with {} entries", name, entries.len());
    Ok(template_id)
}

#[tauri::command]
pub async fn delete_schedule_template(
    pool: DbState<'_>,
    template_id: String,
) -> Result<(), String> {
    sqlx::query("DELETE FROM schedule_templates WHERE id = $1")
        .bind(&template_id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ═══════════════════════════════════════════════════════════════════════════════
// PHASE 2: WATCHLIST → SCHEDULE
// ═══════════════════════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn add_watchlist_item_to_schedule(
    pool: DbState<'_>,
    channel_id: String,
    title: String,
    preferred_date_iso: Option<String>,
) -> Result<String, String> {
    let item: Option<(String, f64)> = sqlx::query_as(
        "SELECT mi.id, mf.duration FROM media_items mi \
         JOIN media_files mf ON mf.media_item_id = mi.id \
         WHERE LOWER(mi.title) = LOWER($1) AND mf.duration > 0 LIMIT 1"
    )
    .bind(&title)
    .fetch_optional(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let (media_item_id, duration) = match item {
        Some(row) => row,
        None => return Err(format!("'{}' is not in your library. Import it first.", title)),
    };

    let after = preferred_date_iso
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);

    let horizon = after + Duration::days(7);
    let latest_end: Option<String> = sqlx::query_scalar(
        "SELECT MAX(se.end_time) FROM schedule_entries se \
         JOIN schedules s ON se.schedule_id = s.id \
         WHERE s.channel_id = $1 AND datetime(se.end_time) > datetime($2) AND datetime(se.end_time) < datetime($3)"
    )
    .bind(&channel_id)
    .bind(after.to_rfc3339())
    .bind(horizon.to_rfc3339())
    .fetch_optional(&*pool)
    .await
    .unwrap_or(None)
    .flatten();

    let slot_start = if let Some(end_str) = latest_end {
        DateTime::parse_from_rfc3339(&end_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or(after)
    } else {
        after
    };
    let slot_end = slot_start + Duration::seconds(duration as i64);

    let schedule_id: String = {
        let existing: Option<String> = sqlx::query_scalar(
            "SELECT id FROM schedules WHERE channel_id = $1 LIMIT 1"
        )
        .bind(&channel_id)
        .fetch_optional(&*pool)
        .await
        .unwrap_or(None);
        if let Some(id) = existing {
            id
        } else {
            let new_id = format!("sched_{}", uuid::Uuid::new_v4());
            sqlx::query(
                "INSERT INTO schedules (id, channel_id, name, start_time, end_time) VALUES ($1, $2, 'Main Schedule', $3, $4)"
            )
            .bind(&new_id)
            .bind(&channel_id)
            .bind(slot_start)
            .bind(slot_start + Duration::days(30))
            .execute(&*pool)
            .await
            .map_err(|e| e.to_string())?;
            new_id
        }
    };

    let entry_id = format!("se_{}", uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO schedule_entries (id, schedule_id, media_item_id, start_time, end_time, is_locked) \
         VALUES ($1, $2, $3, $4, $5, 0)"
    )
    .bind(&entry_id)
    .bind(&schedule_id)
    .bind(&media_item_id)
    .bind(slot_start.to_rfc3339())
    .bind(slot_end.to_rfc3339())
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    info!("Watchlist->Schedule: '{}' scheduled at {}", title, slot_start);
    Ok(format!(
        "Scheduled '{}' at {}",
        title,
        slot_start.format("%a %d %b at %H:%M")
    ))
}

// ═══════════════════════════════════════════════════════════════════════════════
// SETTINGS: get_all_settings (get_setting / set_setting already exist above)
// ═══════════════════════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn get_all_settings(
    pool: DbState<'_>,
) -> Result<std::collections::HashMap<String, String>, String> {
    // Exclude secret API key entries from bulk settings reads (fetched explicitly only by Settings page)
    let rows = sqlx::query("SELECT key, value FROM settings WHERE key NOT LIKE '%_api_key'")
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    let map = rows
        .into_iter()
        .map(|r| (r.get::<String, _>("key"), r.get::<String, _>("value")))
        .collect();
    Ok(map)
}

// ═══════════════════════════════════════════════════════════════════════════════
// PHASE 3: GENRE AFFINITY HEATMAP
// ═══════════════════════════════════════════════════════════════════════════════

#[tauri::command]
pub async fn get_genre_heatmap(pool: DbState<'_>) -> Result<Vec<serde_json::Value>, String> {
    // One query: for every (genre, day-of-week) pair count distinct airings
    // SQLite's strftime('%w', ...) returns 0=Sun, 1=Mon, ..., 6=Sat
    let rows = sqlx::query(
        "SELECT g.name AS genre, \
               strftime('%w', ph.aired_at) AS dow, \
               COUNT(*) AS cnt \
         FROM playback_history ph \
         JOIN media_items mi ON mi.id = ph.media_item_id \
         JOIN media_genres mg ON mg.media_item_id = mi.id \
         JOIN genres g ON g.id = mg.genre_id \
         GROUP BY g.name, dow \
         ORDER BY g.name ASC, dow ASC"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    // Aggregate into genre → [sun, mon, tue, wed, thu, fri, sat]
    let mut map: std::collections::HashMap<String, [i64; 7]> = std::collections::HashMap::new();
    for row in &rows {
        let genre: String = row.get("genre");
        let dow_str: String = row.get("dow");
        let cnt: i64 = row.get("cnt");
        let dow: usize = dow_str.parse::<usize>().unwrap_or(0).min(6);
        let entry = map.entry(genre).or_insert([0i64; 7]);
        entry[dow] = cnt;
    }

    // Sort genres by total plays descending, cap at top 15
    let mut genres: Vec<(String, [i64; 7])> = map.into_iter().collect();
    genres.sort_by(|a, b| {
        let total_a: i64 = a.1.iter().sum();
        let total_b: i64 = b.1.iter().sum();
        total_b.cmp(&total_a)
    });
    genres.truncate(15);

    let result = genres.into_iter().map(|(genre, days)| {
        serde_json::json!({
            "genre": genre,
            "sun": days[0],
            "mon": days[1],
            "tue": days[2],
            "wed": days[3],
            "thu": days[4],
            "fri": days[5],
            "sat": days[6],
            "total": days.iter().sum::<i64>(),
        })
    }).collect();

    Ok(result)
}

/// Dynamically updates the native OS application icons — system tray, window/Alt-Tab
/// switcher (Windows/Linux), and Dock/Cmd+Tab switcher (macOS) — to a celebration's
/// themed half-logo PNG, or restores the original default icon when `png_bytes` is `None`.
#[tauri::command]
pub async fn set_app_theme_icon(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    png_bytes: Option<Vec<u8>>,
) -> Result<(), String> {
    require_main_window(&window)?;
    const MAX_ICON_BYTES: usize = 2 * 1024 * 1024;
    if let Some(ref bytes) = png_bytes {
        if bytes.len() > MAX_ICON_BYTES {
            return Err("Theme icon exceeds 2 MiB safety limit".to_string());
        }
        // Validate PNG before caching or passing to OS APIs
        tauri::image::Image::from_bytes(bytes)
            .map_err(|e| format!("Invalid themed icon PNG: {}", e))?;
    }

    // 0. Cache validated icon bytes for the web player /api/favicon endpoint
    if let Ok(mut guard) = active_theme_icon_bytes().lock() {
        *guard = png_bytes.clone();
    }

    // 1. Update System Tray icon
    if let Some(tray) = app.tray_by_id("main-tray") {
        let tray_img = match &png_bytes {
            Some(bytes) => tauri::image::Image::from_bytes(bytes)
                .map_err(|e| format!("Invalid themed tray icon PNG: {}", e))?,
            None => {
                let default_bytes = include_bytes!("../icons/Szklana_Skryznka.png");
                tauri::image::Image::from_bytes(default_bytes)
                    .map_err(|e| format!("Failed to load default tray icon: {}", e))?
            }
        };
        let _ = tray.set_icon(Some(tray_img));
    }

    // 2. Update Window / Alt-Tab / Taskbar icon (Windows & Linux)
    for window in app.webview_windows().values() {
        match &png_bytes {
            Some(bytes) => {
                if let Ok(win_img) = tauri::image::Image::from_bytes(bytes) {
                    let _ = window.set_icon(win_img);
                }
            }
            None => {
                let default_bytes = include_bytes!("../icons/Szklana_Skryznka.png");
                if let Ok(win_img) = tauri::image::Image::from_bytes(default_bytes) {
                    let _ = window.set_icon(win_img);
                } else if let Some(default_icon) = app.default_window_icon() {
                    let _ = window.set_icon(default_icon.clone());
                }
            }
        }
    }

    // 3. Update macOS Dock & Cmd+Tab ("Alt-Tab") icon natively via NSApplication
    #[cfg(target_os = "macos")]
    {
        let mac_bytes = png_bytes
            .clone()
            .unwrap_or_else(|| include_bytes!("../icons/Szklana_Skryznka.png").to_vec());
        let _ = app.run_on_main_thread(move || {
            use objc2::AnyThread;
            use objc2_app_kit::{NSApplication, NSImage};
            use objc2_foundation::{MainThreadMarker, NSData};

            if let Some(mtm) = MainThreadMarker::new() {
                let ns_app = NSApplication::sharedApplication(mtm);
                let ns_data = NSData::with_bytes(&mac_bytes);
                if let Some(ns_img) = NSImage::initWithData(NSImage::alloc(), &ns_data) {
                    // SAFETY: Verified on AppKit main thread via `MainThreadMarker`; `ns_img` is a valid retained `NSImage`.
                    unsafe {
                        ns_app.setApplicationIconImage(Some(&ns_img));
                    }
                }
            }
        });
    }

    Ok(())
}

/// Downloads all remaining remote (`http://` / `https://` / TMDb `/...`) posters and backdrops
/// in `media_items` into `app_data_dir/posters/` so the library is 100% self-contained for Offline Mode.
#[tauri::command]
pub async fn cache_all_remote_artwork(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    pool: DbState<'_>,
) -> Result<serde_json::Value, String> {
    require_main_window(&window)?;
    let rows = sqlx::query(
        "SELECT id, poster_path, backdrop_path FROM media_items \
         WHERE (poster_path IS NOT NULL AND poster_path != '' AND (poster_path LIKE 'http%' OR poster_path LIKE '/%')) \
            OR (backdrop_path IS NOT NULL AND backdrop_path != '' AND (backdrop_path LIKE 'http%' OR backdrop_path LIKE '/%'))"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut cached_posters: usize = 0;
    let mut cached_backdrops: usize = 0;
    let mut failed: usize = 0;

    for row in rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let poster: Option<String> = row.try_get("poster_path").unwrap_or(None);
        let backdrop: Option<String> = row.try_get("backdrop_path").unwrap_or(None);

        if let Some(ref p) = poster {
            let needs_download = (p.starts_with("http://") || p.starts_with("https://"))
                || (p.starts_with('/') && !std::path::Path::new(p).exists());
            if needs_download {
                if let Some(local) = crate::scanner::download_poster_locally(&app, p).await {
                    let _ = sqlx::query("UPDATE media_items SET poster_path = $1 WHERE id = $2")
                        .bind(&local)
                        .bind(&id)
                        .execute(&*pool)
                        .await;
                    cached_posters += 1;
                } else {
                    failed += 1;
                }
            }
        }

        if let Some(ref b) = backdrop {
            let needs_download = (b.starts_with("http://") || b.starts_with("https://"))
                || (b.starts_with('/') && !std::path::Path::new(b).exists());
            if needs_download {
                if let Some(local) = crate::scanner::download_poster_locally(&app, b).await {
                    let _ = sqlx::query("UPDATE media_items SET backdrop_path = $1 WHERE id = $2")
                        .bind(&local)
                        .bind(&id)
                        .execute(&*pool)
                        .await;
                    cached_backdrops += 1;
                } else {
                    failed += 1;
                }
            }
        }
    }

    if cached_posters > 0 || cached_backdrops > 0 {
        let _ = app.emit("library-updated", ());
    }

    Ok(serde_json::json!({
        "cached_posters": cached_posters,
        "cached_backdrops": cached_backdrops,
        "failed": failed
    }))
}

#[cfg(test)]
mod wp02_tests {
    use super::*;

    #[test]
    fn cors_allowlist_blocks_untrusted_origins() {
        assert_eq!(
            resolve_allowed_cors_origin("GET /api/now-playing HTTP/1.1\r\nOrigin: https://evil.example\r\n\r\n"),
            "http://127.0.0.1:8098"
        );
        assert_eq!(
            resolve_allowed_cors_origin("GET /hls/stream.m3u8 HTTP/1.1\r\nOrigin: tauri://localhost\r\n\r\n"),
            "tauri://localhost"
        );
        assert_eq!(
            resolve_allowed_cors_origin("GET /hls/stream.m3u8 HTTP/1.1\r\nOrigin: http://localhost:1420\r\n\r\n"),
            "http://localhost:1420"
        );
    }

    #[test]
    fn byte_range_parser_prevents_underflow_and_clamps_end() {
        // Inverted range must return Err(()) -> 416, never underflow/panic
        assert_eq!(parse_byte_range("Range: bytes=500-100\r\n", 1000), Err(()));
        // Start beyond EOF must return Err(())
        assert_eq!(parse_byte_range("Range: bytes=1000-1200\r\n", 1000), Err(()));
        // End beyond EOF must clamp to file_size - 1
        assert_eq!(parse_byte_range("Range: bytes=100-999999\r\n", 1000), Ok(Some((100, 999))));
        // Open-ended range
        assert_eq!(parse_byte_range("Range: bytes=250-\r\n", 1000), Ok(Some((250, 999))));
        // Suffix range
        assert_eq!(parse_byte_range("Range: bytes=-200\r\n", 1000), Ok(Some((800, 999))));
        // No Range header
        assert_eq!(parse_byte_range("GET /media_file HTTP/1.1\r\n", 1000), Ok(None));
    }

    #[test]
    fn poster_path_validator_blocks_traversal_and_outside_files() {
        let base = std::env::temp_dir().join(format!("szklana_wp02_test_{}", uuid::Uuid::new_v4()));
        let posters_dir = base.join("posters");
        std::fs::create_dir_all(&posters_dir).unwrap();

        let valid_poster = posters_dir.join("ok.jpg");
        let outside_img = base.join("secret.jpg");
        let bad_ext = posters_dir.join("db.sqlite");
        std::fs::write(&valid_poster, b"jpg").unwrap();
        std::fs::write(&outside_img, b"secret").unwrap();
        std::fs::write(&bad_ext, b"db").unwrap();

        assert!(validate_poster_path(valid_poster.to_str().unwrap(), &posters_dir).is_some());
        assert!(validate_poster_path(outside_img.to_str().unwrap(), &posters_dir).is_none());
        assert!(validate_poster_path(bad_ext.to_str().unwrap(), &posters_dir).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn launch_guard_resets_atomic_on_drop() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let flag = AtomicBool::new(true);
        {
            let _guard = LaunchGuard(&flag);
            assert!(flag.load(Ordering::SeqCst));
        }
        assert!(!flag.load(Ordering::SeqCst));
    }

    #[test]
    fn csrf_header_and_origin_validation() {
        let valid_req = "POST /api/switch-audio?track=1 HTTP/1.1\r\nOrigin: http://127.0.0.1:8098\r\nx-szklana-action: switch-audio\r\n\r\n";
        assert!(is_trusted_player_origin(valid_req));
        assert_eq!(extract_http_header(valid_req, "X-Szklana-Action"), Some("switch-audio"));

        let evil_req = "POST /api/switch-audio?track=1 HTTP/1.1\r\nOrigin: https://evil.example\r\nX-Szklana-Action: switch-audio\r\n\r\n";
        assert!(!is_trusted_player_origin(evil_req));

        let no_origin_req = "POST /api/switch-audio?track=1 HTTP/1.1\r\nX-Szklana-Action: switch-audio\r\n\r\n";
        assert!(!is_trusted_player_origin(no_origin_req));
    }

    #[test]
    fn srt_to_webvtt_shifted_adjusts_timestamps_and_preserves_formatting() {
        let srt = "1\n00:00:02,000 --> 00:00:04,500\nToo early\n\n2\n00:00:15,000 --> 00:00:18,500\n<i>Hello world</i>\n";
        let vtt = srt_to_webvtt_shifted(srt, 10.0);
        assert!(vtt.starts_with("WEBVTT"));
        assert!(!vtt.contains("Too early"), "cues ending before offset should be dropped");
        assert!(vtt.contains("00:00:05.000 --> 00:00:08.500"));
        assert!(vtt.contains("<i>Hello world</i>"));
    }

    #[test]
    fn text_subtitle_codec_filter_excludes_bitmap_formats() {
        assert!(is_text_subtitle_codec("subrip"));
        assert!(is_text_subtitle_codec("ass"));
        assert!(is_text_subtitle_codec("webvtt"));
        assert!(is_text_subtitle_codec("mov_text"));
        assert!(!is_text_subtitle_codec("hdmv_pgs_subtitle"));
        assert!(!is_text_subtitle_codec("dvd_subtitle"));
    }

    #[test]
    fn opensubtitles_hash_is_deterministic_and_16_hex_chars() {
        let path = std::env::temp_dir().join(format!("szklana_hash_test_{}.bin", uuid::Uuid::new_v4()));
        // Must be >= 128 KB (64 KB head + 64 KB tail)
        let data = vec![0x42u8; 160 * 1024];
        std::fs::write(&path, &data).unwrap();
        let (h1, sz1) = compute_opensubtitles_hash(path.to_str().unwrap()).expect("hash should succeed");
        let (h2, sz2) = compute_opensubtitles_hash(path.to_str().unwrap()).expect("hash should succeed");
        assert_eq!(h1, h2);
        assert_eq!(sz1, sz2);
        assert_eq!(sz1, (160 * 1024) as u64);
        assert_eq!(h1.len(), 16);
        assert!(h1.chars().all(|c| c.is_ascii_hexdigit()));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn subtitle_scorer_prefers_moviehash_over_popular_mismatch() {
        let exact = score_subtitle_candidate(
            "perfect.blue.1997.1080p.bluray.x264.mkv",
            "Perfect.Blue.1997.1080p.BluRay.x264",
            true,
            true,
            false,
            false,
            false,
            50,
            Some(5),
        );
        let generic_mt = score_subtitle_candidate(
            "perfect.blue.1997.1080p.bluray.x264.mkv",
            "Perfect.Blue.WEB-DL",
            false,
            false,
            true,
            false,
            true,
            50_000,
            Some(100),
        );
        assert!(exact > generic_mt, "moviehash + trusted BluRay ({}) should outrank MT WEB-DL ({})", exact, generic_mt);
    }

    #[test]
    fn host_header_blocks_dns_rebinding_and_utf8_percent_decode_works() {
        assert!(is_allowed_local_host("GET /api/now-playing HTTP/1.1\r\nHost: 127.0.0.1:8098\r\n\r\n"));
        assert!(is_allowed_local_host("GET /api/now-playing HTTP/1.1\r\nHost: localhost:8098\r\n\r\n"));
        assert!(!is_allowed_local_host("GET /api/now-playing HTTP/1.1\r\nHost: attacker.evil:8098\r\n\r\n"));
        // UTF-8 multi-byte percent decoding (e.g. French "Été" + literal "+")
        assert_eq!(percent_decode_simple("%C3%89t%C3%A9+2026"), "Été+2026");
        // /media_file containment rejects non-registered and .ts files
        assert!(validate_registered_media_file("/tmp/app.ts", &["mkv", "mp4"]).is_none());
        assert!(validate_registered_media_file("/etc/../etc/passwd.mp4", &["mkv", "mp4"]).is_none());
    }
}
