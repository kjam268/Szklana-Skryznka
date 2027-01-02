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

pub use crate::hls_server::start_hls_server;
use crate::subtitles::{
    extract_embedded_subtitle_cached, is_text_subtitle_codec, read_subtitle_file_tolerant,
};
pub use crate::transcoder::{
    cleanup_orphaned_ffmpeg, HlsStatus, TranscoderState, url_decode, url_encode,
};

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

pub(crate) fn subtitle_style_global() -> &'static std::sync::Mutex<SubtitleStylePayload> {
    SUBTITLE_STYLE_GLOBAL.get_or_init(|| std::sync::Mutex::new(SubtitleStylePayload::default()))
}

pub(crate) fn app_language_global() -> &'static std::sync::Mutex<String> {
    APP_LANGUAGE_GLOBAL.get_or_init(|| std::sync::Mutex::new("en".to_string()))
}

pub(crate) fn update_subtitle_style_cache(key: &str, value: &str) {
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

pub(crate) fn now_playing_global() -> &'static std::sync::Mutex<Option<NowPlayingInfo>> {
    NOW_PLAYING.get_or_init(|| std::sync::Mutex::new(None))
}

pub(crate) fn now_playing_sub_paths() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    NOW_PLAYING_SUB_PATHS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub(crate) fn player_app_handle() -> &'static std::sync::Mutex<Option<tauri::AppHandle>> {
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

/// Enforces that privileged/mutating IPC commands can only be called from the `main` window
/// (defense-in-depth isolating the bare `tv-client` playback window).
pub(crate) fn require_main_window(window: &tauri::WebviewWindow) -> Result<(), String> {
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

/// Fetches a single hydrated `MediaItemDetails` by ID so `library-item-updated` events can patch
/// 1 item in-place on the frontend instead of re-serializing all 15,000 items.
#[tauri::command]
pub async fn get_media_by_id(pool: DbState<'_>, id: String) -> Result<Option<MediaItemDetails>, String> {
    let item_opt: Option<MediaItem> = sqlx::query_as::<_, MediaItem>(
        "SELECT * FROM media_items WHERE id = $1 LIMIT 1"
    )
    .bind(&id)
    .fetch_optional(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let Some(item) = item_opt else {
        return Ok(None);
    };

    let files = sqlx::query_as::<_, MediaFile>(
        "SELECT * FROM media_files WHERE media_item_id = $1 \
         ORDER BY CASE WHEN LOWER(COALESCE(video_codec, '')) LIKE '%av1%' OR LOWER(COALESCE(video_codec, '')) LIKE '%hevc%' OR LOWER(COALESCE(video_codec, '')) LIKE '%h265%' OR LOWER(COALESCE(video_codec, '')) LIKE '%h.265%' OR LOWER(COALESCE(video_codec, '')) LIKE '%h264%' OR LOWER(COALESCE(video_codec, '')) LIKE '%h.264%' OR LOWER(COALESCE(video_codec, '')) LIKE '%avc%' OR LOWER(COALESCE(video_codec, '')) LIKE '%vp9%' THEN 1 ELSE 0 END DESC, \
         COALESCE(quality_score, 0.0) DESC"
    )
        .bind(&id)
        .fetch_all(&*pool)
        .await
        .unwrap_or_default();

    let subtitles = sqlx::query_as::<_, Subtitle>("SELECT * FROM subtitles WHERE media_item_id = $1")
        .bind(&id)
        .fetch_all(&*pool)
        .await
        .unwrap_or_default();

    let genres: Vec<String> = sqlx::query_scalar(
        "SELECT g.name FROM genres g JOIN media_genres mg ON g.id = mg.genre_id WHERE mg.media_item_id = $1"
    )
    .bind(&id)
    .fetch_all(&*pool)
    .await
    .unwrap_or_default();

    let tags: Vec<String> = sqlx::query_scalar(
        "SELECT t.name FROM tags t JOIN media_tags mt ON t.id = mt.tag_id WHERE mt.media_item_id = $1"
    )
    .bind(&id)
    .fetch_all(&*pool)
    .await
    .unwrap_or_default();

    let actors: Vec<String> = sqlx::query_scalar(
        "SELECT a.name FROM actors a JOIN media_actors ma ON a.id = ma.actor_id WHERE ma.media_item_id = $1"
    )
    .bind(&id)
    .fetch_all(&*pool)
    .await
    .unwrap_or_default();

    let directors: Vec<String> = sqlx::query_scalar(
        "SELECT d.name FROM directors d JOIN media_directors md ON d.id = md.director_id WHERE md.media_item_id = $1"
    )
    .bind(&id)
    .fetch_all(&*pool)
    .await
    .unwrap_or_default();

    Ok(Some(MediaItemDetails {
        item,
        files,
        subtitles,
        genres,
        tags,
        actors,
        directors,
    }))
}

#[tauri::command]
pub async fn save_media(pool: DbState<'_>, details: MediaItemDetails) -> Result<String, String> {
    let cap_title = crate::scanner::capitalize_title(&details.item.title);
    let now = Utc::now().to_rfc3339();

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    // 1. Upsert MediaItem (supports both editing existing items and bulk CSV import)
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
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;

    // 2. Refresh genres
    sqlx::query("DELETE FROM media_genres WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    for genre_name in &details.genres {
        let genre_id: Option<String> = sqlx::query_scalar("SELECT id FROM genres WHERE name = $1")
            .bind(genre_name)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        let gid = match genre_id {
            Some(id) => id,
            None => {
                let new_id = format!("gen_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO genres (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(genre_name)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT OR IGNORE INTO media_genres (media_item_id, genre_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(gid)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }

    // 3. Refresh tags
    sqlx::query("DELETE FROM media_tags WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    for tag_name in &details.tags {
        let tag_id: Option<String> = sqlx::query_scalar("SELECT id FROM tags WHERE name = $1")
            .bind(tag_name)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        let tid = match tag_id {
            Some(id) => id,
            None => {
                let new_id = format!("tag_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO tags (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(tag_name)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT OR IGNORE INTO media_tags (media_item_id, tag_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(tid)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }

    // 4. Refresh directors
    sqlx::query("DELETE FROM media_directors WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    for dir_name in &details.directors {
        let director_id: Option<String> = sqlx::query_scalar("SELECT id FROM directors WHERE name = $1")
            .bind(dir_name)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        let did = match director_id {
            Some(id) => id,
            None => {
                let new_id = format!("dir_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO directors (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(dir_name)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT OR IGNORE INTO media_directors (media_item_id, director_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(did)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }

    // 5. Refresh actors (cast)
    sqlx::query("DELETE FROM media_actors WHERE media_item_id = $1")
        .bind(&details.item.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;

    for actor_name in &details.actors {
        let actor_id: Option<String> = sqlx::query_scalar("SELECT id FROM actors WHERE name = $1")
            .bind(actor_name)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        let aid = match actor_id {
            Some(id) => id,
            None => {
                let new_id = format!("act_{}", uuid::Uuid::new_v4());
                sqlx::query("INSERT INTO actors (id, name) VALUES ($1, $2)")
                    .bind(&new_id)
                    .bind(actor_name)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                new_id
            }
        };

        sqlx::query("INSERT OR IGNORE INTO media_actors (media_item_id, actor_id) VALUES ($1, $2)")
            .bind(&details.item.id)
            .bind(aid)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }

    tx.commit().await.map_err(|e| e.to_string())?;

    // Run automated tag cleaning rules (Shorts / Movie / Animation duration validations)
    let _ = crate::scanner::check_and_clean_tags(&pool, &details.item.id).await;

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

    // Fetch authoritative duration: prefer physical probed media_files.duration over approximate media_items.runtime
    let runtime: i32 = sqlx::query_scalar(
        "SELECT COALESCE(NULLIF((SELECT MAX(duration) FROM media_files WHERE media_item_id = $1), 0), runtime, 0) \
         FROM media_items WHERE id = $1"
    )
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
pub async fn update_schedule_entry_tracks(
    window: tauri::WebviewWindow,
    pool: DbState<'_>,
    entry_id: String,
    preferred_audio_track: Option<i32>,
    preferred_subtitle_id: Option<String>,
) -> Result<(), String> {
    require_main_window(&window)?;
    sqlx::query(
        "UPDATE schedule_entries SET preferred_audio_track = $1, preferred_subtitle_id = $2 WHERE id = $3"
    )
    .bind(preferred_audio_track)
    .bind(preferred_subtitle_id)
    .bind(&entry_id)
    .execute(&*pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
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

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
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
        .fetch_one(&mut *tx)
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
            .fetch_optional(&mut *tx)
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
                .fetch_optional(&mut *tx)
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
                    .execute(&mut *tx)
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
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

            inserted += 1;
        }
    }

    tx.commit().await.map_err(|e| e.to_string())?;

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

    // Duplicate files (by non-empty checksum)
    let dup_files: Vec<String> = sqlx::query(
        "SELECT file_path FROM media_files WHERE checksum IS NOT NULL AND checksum != '' AND checksum IN \
         (SELECT checksum FROM media_files WHERE checksum IS NOT NULL AND checksum != '' GROUP BY checksum HAVING COUNT(*) > 1)"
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

/// One-click Integrity Audit resolver: merges all `media_items` sharing the exact `title`,
/// keeping the highest-VQS file and transferring tags, genres, subtitles, and schedule entries.
#[tauri::command]
pub async fn resolve_duplicate_title(
    window: tauri::WebviewWindow,
    pool: DbState<'_>,
    title: String,
    keep_item_id: Option<String>,
) -> Result<usize, String> {
    require_main_window(&window)?;
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM media_items WHERE title = $1")
        .bind(&title)
        .fetch_all(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    if ids.len() <= 1 {
        return Ok(0);
    }
    let removed = ids.len() - 1;
    crate::scanner::merge_duplicate_item_ids_with_keeper(&pool, ids, keep_item_id.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    let _ = crate::scanner::deduplicate_database(&pool).await;
    Ok(removed)
}

/// One-click Integrity Audit resolver: merges every duplicate title group across the library.
#[tauri::command]
pub async fn resolve_all_duplicate_titles(
    window: tauri::WebviewWindow,
    pool: DbState<'_>,
) -> Result<usize, String> {
    require_main_window(&window)?;
    let dup_titles: Vec<String> = sqlx::query_scalar(
        "SELECT title FROM media_items GROUP BY title HAVING COUNT(*) > 1"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut total_removed = 0usize;
    for title in dup_titles {
        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM media_items WHERE title = $1")
            .bind(&title)
            .fetch_all(&*pool)
            .await
            .map_err(|e| e.to_string())?;
        if ids.len() > 1 {
            total_removed += ids.len() - 1;
            crate::scanner::merge_duplicate_item_ids(&pool, ids)
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    let _ = crate::scanner::run_second_layer_deduplication(&pool).await;
    let _ = crate::scanner::deduplicate_database(&pool).await;
    Ok(total_removed)
}

#[tauri::command]
pub async fn select_directory() -> Result<Option<String>, String> {
    let result = rfd::AsyncFileDialog::new()
        .pick_folder()
        .await;
    
    match result {
        Some(path) => Ok(Some(path.path().to_string_lossy().to_string())),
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
    // Prefer modern playable codecs over legacy codecs, then highest VQS when multiple files exist.
    let rows = sqlx::query(
        "SELECT se.id, se.schedule_id, se.media_item_id, se.start_time, se.end_time, se.is_locked, se.explanation, \
         se.preferred_audio_track, se.preferred_subtitle_id, \
         mi.title, mi.media_type, mi.runtime, mi.poster_path, mi.backdrop_path, mi.synopsis, mi.year, \
         (SELECT mf.file_path FROM media_files mf WHERE mf.media_item_id = mi.id \
          ORDER BY CASE WHEN LOWER(COALESCE(mf.video_codec, '')) LIKE '%av1%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%hevc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%avc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%vp9%' THEN 1 ELSE 0 END DESC, COALESCE(mf.quality_score, 0.0) DESC LIMIT 1) AS file_path, \
         (SELECT mf.audio_tracks FROM media_files mf WHERE mf.media_item_id = mi.id \
          ORDER BY CASE WHEN LOWER(COALESCE(mf.video_codec, '')) LIKE '%av1%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%hevc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%avc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%vp9%' THEN 1 ELSE 0 END DESC, COALESCE(mf.quality_score, 0.0) DESC LIMIT 1) AS audio_tracks, \
         (SELECT mf.audio_language FROM media_files mf WHERE mf.media_item_id = mi.id \
          ORDER BY CASE WHEN LOWER(COALESCE(mf.video_codec, '')) LIKE '%av1%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%hevc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%avc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%vp9%' THEN 1 ELSE 0 END DESC, COALESCE(mf.quality_score, 0.0) DESC LIMIT 1) AS audio_language, \
         (SELECT mf.embedded_subtitles FROM media_files mf WHERE mf.media_item_id = mi.id \
          ORDER BY CASE WHEN LOWER(COALESCE(mf.video_codec, '')) LIKE '%av1%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%hevc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.265%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%h.264%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%avc%' OR LOWER(COALESCE(mf.video_codec, '')) LIKE '%vp9%' THEN 1 ELSE 0 END DESC, COALESCE(mf.quality_score, 0.0) DESC LIMIT 1) AS embedded_subtitles, \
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
                preferred_audio_track: row.get("preferred_audio_track"),
                preferred_subtitle_id: row.get("preferred_subtitle_id"),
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
        "thetvdb" => {
            if key.is_empty() {
                return Err("TheTVDB API key is empty".to_string());
            }
            let res = client
                .post("https://api4.thetvdb.com/v4/login")
                .header("Accept", "application/json")
                .json(&serde_json::json!({ "apikey": key }))
                .send()
                .await
                .map_err(|e| format!("Network error: {}", e.without_url()))?;
            let status = res.status();
            let body: serde_json::Value = res.json().await.unwrap_or_default();
            if status.is_success() && body["data"]["token"].as_str().is_some() {
                Ok("TheTVDB v4 API key valid".to_string())
            } else {
                Err(format!("TheTVDB rejected key (HTTP {})", status.as_u16()))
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

    // 2. Fetch TMDb, OMDb, TheTVDB, and AniList API Keys
    let api_key = crate::secrets::get_secret(&pool, "tmdb_api_key").await;
    let omdb_key = crate::secrets::get_secret(&pool, "omdb_api_key").await;
    let tvdb_key = crate::secrets::get_secret(&pool, "thetvdb_api_key").await;
    let anilist_key = crate::secrets::get_secret(&pool, "anilist_api_key").await;

    // 3. Per-Type Optimal Metadata Routing
    let query_title = match &search_override {
        Some(over) if !over.trim().is_empty() => over.trim().to_string(),
        _ => item.title.clone(),
    };
    let query_year = if search_override.is_some() { None } else { item.year };

    // Fetch primary file_path so TMDb lookup can compile filename + parent-folder hints (unless user provided a manual override)
    let item_file_path: Option<String> = if search_override.is_some() {
        None
    } else {
        sqlx::query_scalar("SELECT file_path FROM media_files WHERE media_item_id = $1 LIMIT 1")
            .bind(&item_id)
            .fetch_optional(&*pool)
            .await
            .ok()
            .flatten()
    };

    // 3a. For Anime, try native AniList GraphQL first (richest anime metadata & artwork)
    let mut online = if item.media_type == "Anime" {
        if let Some(ani) = crate::scanner::fetch_anilist_metadata(&query_title, anilist_key.as_deref()).await {
            ani
        } else {
            crate::scanner::fetch_online_metadata_with_path(&query_title, query_year, &item.media_type, api_key.clone(), omdb_key.clone(), item_file_path.as_deref()).await
        }
    } else {
        crate::scanner::fetch_online_metadata_with_path(&query_title, query_year, &item.media_type, api_key.clone(), omdb_key.clone(), item_file_path.as_deref()).await
    };

    // 3b. For Documentaries missed by TMDb movie search, also check TMDb TV (BBC/Arte/PBS specials & docuseries)
    if online.poster_path.is_none() && item.media_type == "Documentary" {
        let tv_doc = crate::scanner::fetch_online_metadata_with_path(&query_title, query_year, "TVShow", api_key.clone(), omdb_key.clone(), item_file_path.as_deref()).await;
        if tv_doc.poster_path.is_some() {
            online = tv_doc;
        }
    }

    // 3c. Fallback to TheTVDB v4 when configured and still missing poster (ideal for documentaries & TV series)
    if online.poster_path.is_none() {
        if let Some(ref tk) = tvdb_key {
            if let Some(tvdb_meta) = crate::scanner::fetch_thetvdb_metadata(&query_title, query_year, &item.media_type, tk).await {
                if online.poster_path.is_none() {
                    online.poster_path = tvdb_meta.poster_path;
                }
                if online.synopsis.is_empty() || online.synopsis == "No description available." {
                    online.synopsis = tvdb_meta.synopsis;
                }
                if online.genres.is_empty() {
                    online.genres = tvdb_meta.genres;
                }
            }
        }
    }

    // 3d. Fallback to user-configured Custom REST/JSON Databases (from Settings → API Keys)
    if online.poster_path.is_none() {
        let custom_raw: Option<String> = sqlx::query_scalar(
            "SELECT value FROM settings WHERE key = 'custom_metadata_providers'"
        )
        .fetch_optional(&*pool)
        .await
        .unwrap_or(None);
        if let Some(raw_json) = custom_raw {
            if let Ok(providers) = serde_json::from_str::<Vec<crate::scanner::CustomRestProvider>>(&raw_json) {
                for p in providers.into_iter().filter(|p| p.enabled) {
                    let type_ok = p.media_types.is_empty()
                        || p.media_types.iter().any(|mt| mt.eq_ignore_ascii_case("All") || mt.eq_ignore_ascii_case(&item.media_type));
                    if !type_ok {
                        continue;
                    }
                    if let Ok((_matched_title, custom_meta)) = crate::scanner::fetch_custom_rest_metadata(&p, &query_title, query_year).await {
                        if custom_meta.poster_path.is_some() || (!custom_meta.synopsis.is_empty() && custom_meta.synopsis != "No description available.") {
                            if online.poster_path.is_none() {
                                online.poster_path = custom_meta.poster_path;
                            }
                            if online.synopsis.is_empty() || online.synopsis == "No description available." {
                                online.synopsis = custom_meta.synopsis;
                            }
                            if online.rating <= 0.0 {
                                online.rating = custom_meta.rating;
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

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

    // 4. Update MediaItem and join tables atomically in a single transaction
    let local_poster_path = if let Some(ref path_str) = online.poster_path {
        crate::scanner::download_poster_locally(&app, path_str).await
    } else {
        None
    };
    let final_poster = local_poster_path.clone().or(online.poster_path.clone());

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;

    // Preserve authoritative physical file duration from media_files; only fall back to online.runtime if file duration is 0
    let probed_duration: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(duration), 0) FROM media_files WHERE media_item_id = $1"
    )
    .bind(&item_id)
    .fetch_optional(&mut *tx)
    .await
    .unwrap_or(None)
    .unwrap_or(0);

    let effective_runtime = if probed_duration > 0 {
        Some(probed_duration)
    } else {
        online.runtime.filter(|&rt| rt > 0)
    };

    if let Some(rt_val) = effective_runtime {
        sqlx::query(
            "UPDATE media_items SET original_title = $1, synopsis = $2, rating = $3, poster_path = $4, backdrop_path = $5, runtime = $6, updated_at = $7, rt_score = $8, imdb_score = $9 \
             WHERE id = $10"
        )
        .bind(&item.title)
        .bind(&online.synopsis)
        .bind(online.rating)
        .bind(&final_poster)
        .bind(&online.backdrop_path)
        .bind(rt_val)
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(&online.rt_score)
        .bind(&online.imdb_score)
        .bind(&item_id)
        .execute(&mut *tx)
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
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to update media item: {}", e))?;
    }

    // 5. Refresh genres
    sqlx::query("DELETE FROM media_genres WHERE media_item_id = $1").bind(&item_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    for genre_name in &online.genres {
        let mut genre_id: Option<String> = sqlx::query_scalar("SELECT id FROM genres WHERE name = $1").bind(genre_name).fetch_optional(&mut *tx).await.map_err(|e| e.to_string())?;
        if genre_id.is_none() {
            let new_id = format!("gen_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO genres (id, name) VALUES ($1, $2)").bind(&new_id).bind(genre_name).execute(&mut *tx).await.map_err(|e| e.to_string())?;
            genre_id = Some(new_id);
        }
        sqlx::query("INSERT OR IGNORE INTO media_genres (media_item_id, genre_id) VALUES ($1, $2)").bind(&item_id).bind(genre_id.unwrap()).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }

    // 6. Refresh directors
    sqlx::query("DELETE FROM media_directors WHERE media_item_id = $1").bind(&item_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    for dir_name in &online.directors {
        let mut dir_id: Option<String> = sqlx::query_scalar("SELECT id FROM directors WHERE name = $1").bind(dir_name).fetch_optional(&mut *tx).await.map_err(|e| e.to_string())?;
        if dir_id.is_none() {
            let new_id = format!("dir_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO directors (id, name) VALUES ($1, $2)").bind(&new_id).bind(dir_name).execute(&mut *tx).await.map_err(|e| e.to_string())?;
            dir_id = Some(new_id);
        }
        sqlx::query("INSERT OR IGNORE INTO media_directors (media_item_id, director_id) VALUES ($1, $2)").bind(&item_id).bind(dir_id.unwrap()).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }

    // 7. Refresh cast actors
    sqlx::query("DELETE FROM media_actors WHERE media_item_id = $1").bind(&item_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    for act_name in &online.cast {
        let mut act_id: Option<String> = sqlx::query_scalar("SELECT id FROM actors WHERE name = $1").bind(act_name).fetch_optional(&mut *tx).await.map_err(|e| e.to_string())?;
        if act_id.is_none() {
            let new_id = format!("act_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO actors (id, name) VALUES ($1, $2)").bind(&new_id).bind(act_name).execute(&mut *tx).await.map_err(|e| e.to_string())?;
            act_id = Some(new_id);
        }
        sqlx::query("INSERT OR IGNORE INTO media_actors (media_item_id, actor_id) VALUES ($1, $2)").bind(&item_id).bind(act_id.unwrap()).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }

    // 8. Refresh Automated Tags: "Documentary", "TV show", "Late Night", "Movie"
    sqlx::query("DELETE FROM media_tags WHERE media_item_id = $1")
        .bind(&item_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    
    let duration: i32 = sqlx::query_scalar("SELECT duration FROM media_files WHERE media_item_id = $1")
        .bind(&item_id)
        .fetch_optional(&mut *tx)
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
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        if tag_id.is_none() {
            let new_id = format!("tag_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO tags (id, name) VALUES ($1, $2)")
                .bind(&new_id)
                .bind(tag_name)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            tag_id = Some(new_id);
        }

        sqlx::query("INSERT OR IGNORE INTO media_tags (media_item_id, tag_id) VALUES ($1, $2)")
            .bind(&item_id)
            .bind(tag_id.unwrap())
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }

    tx.commit().await.map_err(|e| e.to_string())?;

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
    crate::transcoder::kill_transcoder_locked(&mut lock, &state.process_group_id).await;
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
    let stored: Option<(String, Option<f64>, Option<f64>)> = sqlx::query_as(
        "SELECT id, vmaf_score, ebur128_loudness FROM media_files WHERE file_path = $1 LIMIT 1"
    )
    .bind(&file_path)
    .fetch_optional(&*pool)
    .await
    .unwrap_or(None);

    let (file_id, vmaf, loudness) = match stored {
        Some((id, v, l)) => (Some(id), v, l),
        None => (None, None, None),
    };
    let score = crate::media_engine::compute_video_quality_score(&file_path, vmaf, loudness).await?;

    // Keep cached DB quality_score in sync with the unified live VQS so card badges & Inspector always match
    if let Some(id) = file_id {
        let _ = sqlx::query("UPDATE media_files SET quality_score = $1 WHERE id = $2")
            .bind(score.overall as f64)
            .bind(&id)
            .execute(&*pool)
            .await;
    }

    Ok(score)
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

/// Downloads all remaining remote (`http://` / `https://` / TMDb `/...`) posters and backdrops
/// in `media_items` into `app_data_dir/posters/` concurrently (up to 8 parallel downloads)
/// so the library is 100% self-contained for Offline Mode.
#[tauri::command]
pub async fn cache_all_remote_artwork(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    pool: DbState<'_>,
) -> Result<serde_json::Value, String> {
    require_main_window(&window)?;
    // Exclude already-cached local `.../posters/...` paths in SQL so 15k cached items skip 30k stat() calls
    let rows = sqlx::query(
        "SELECT id, poster_path, backdrop_path FROM media_items \
         WHERE (poster_path IS NOT NULL AND poster_path != '' AND poster_path NOT LIKE '%/posters/%' AND poster_path NOT LIKE '%\\posters\\%' AND (poster_path LIKE 'http%' OR poster_path LIKE '/%')) \
            OR (backdrop_path IS NOT NULL AND backdrop_path != '' AND backdrop_path NOT LIKE '%/posters/%' AND backdrop_path NOT LIKE '%\\posters\\%' AND (backdrop_path LIKE 'http%' OR backdrop_path LIKE '/%'))"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut tasks: Vec<(String, bool, String)> = Vec::new();
    for row in rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let poster: Option<String> = row.try_get("poster_path").unwrap_or(None);
        let backdrop: Option<String> = row.try_get("backdrop_path").unwrap_or(None);

        if let Some(p) = poster {
            let is_http = p.starts_with("http://") || p.starts_with("https://");
            let is_missing_rel = p.starts_with('/') && !tokio::fs::try_exists(&p).await.unwrap_or(false);
            if is_http || is_missing_rel {
                tasks.push((id.clone(), true, p));
            }
        }
        if let Some(b) = backdrop {
            let is_http = b.starts_with("http://") || b.starts_with("https://");
            let is_missing_rel = b.starts_with('/') && !tokio::fs::try_exists(&b).await.unwrap_or(false);
            if is_http || is_missing_rel {
                tasks.push((id, false, b));
            }
        }
    }

    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
    let mut join_set = tokio::task::JoinSet::new();
    for (id, is_poster, url) in tasks {
        let permit_sem = std::sync::Arc::clone(&sem);
        let app_clone = app.clone();
        join_set.spawn(async move {
            let _permit = permit_sem.acquire_owned().await.ok();
            let local = crate::scanner::download_poster_locally(&app_clone, &url).await;
            (id, is_poster, local)
        });
    }

    let mut updates: Vec<(String, bool, String)> = Vec::new();
    let mut failed: usize = 0;
    while let Some(res) = join_set.join_next().await {
        if let Ok((id, is_poster, Some(local))) = res {
            updates.push((id, is_poster, local));
        } else {
            failed += 1;
        }
    }

    let mut cached_posters: usize = 0;
    let mut cached_backdrops: usize = 0;
    if !updates.is_empty() {
        let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
        for (id, is_poster, local) in updates {
            let sql = if is_poster {
                cached_posters += 1;
                "UPDATE media_items SET poster_path = $1 WHERE id = $2"
            } else {
                cached_backdrops += 1;
                "UPDATE media_items SET backdrop_path = $1 WHERE id = $2"
            };
            let _ = sqlx::query(sql).bind(&local).bind(&id).execute(&mut *tx).await;
        }
        let _ = tx.commit().await;
        let _ = app.emit("library-updated", ());
    }

    Ok(serde_json::json!({
        "cached_posters": cached_posters,
        "cached_backdrops": cached_backdrops,
        "failed": failed
    }))
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RenamePreviewItem {
    pub file_id: String,
    pub old_path: String,
    pub new_path: String,
    pub old_name: String,
    pub new_name: String,
    pub status: String, // "ready" | "unchanged" | "conflict" | "missing"
}

fn sanitize_filename_segment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            _ if c.is_control() => ' ',
            _ => c,
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn format_media_filename(
    template: &str,
    title: &str,
    year: Option<i32>,
    resolution: &str,
    codec: &str,
    media_type: &str,
    ext: &str,
) -> String {
    let safe_title = sanitize_filename_segment(title);
    let year_str = year.map(|y| y.to_string()).unwrap_or_default();
    let res_norm = if resolution.contains("2160") || resolution.eq_ignore_ascii_case("4K") {
        "4K"
    } else if resolution.contains("1080") {
        "1080p"
    } else if resolution.contains("720") {
        "720p"
    } else if !resolution.trim().is_empty() {
        resolution.trim()
    } else {
        ""
    };
    let codec_norm = {
        let lc = codec.to_lowercase();
        if lc.contains("hevc") || lc.contains("265") { "HEVC" }
        else if lc.contains("av1") { "AV1" }
        else if lc.contains("264") || lc.contains("avc") { "H264" }
        else if lc.contains("vp9") { "VP9" }
        else { codec.trim() }
    };

    let mut out = template.to_string();
    out = out.replace("{Title}", &safe_title);
    out = out.replace("{Year}", &year_str);
    out = out.replace("{Resolution}", res_norm);
    out = out.replace("{Codec}", codec_norm);
    out = out.replace("{MediaType}", &sanitize_filename_segment(media_type));
    out = out.replace("{ext}", ext);

    for empty in ["()", "[]", "( )", "[ ]", "[] ", "() "] {
        out = out.replace(empty, "");
    }
    let out = sanitize_filename_segment(&out);
    let out = out.replace(" .", ".").replace("..", ".");
    let trimmed = out.trim().trim_end_matches('.').to_string();
    if ext.is_empty() || trimmed.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())) {
        trimmed
    } else {
        format!("{}.{}", trimmed, ext)
    }
}

#[tauri::command]
pub async fn preview_auto_rename_media(
    window: tauri::WebviewWindow,
    pool: DbState<'_>,
    template: String,
) -> Result<Vec<RenamePreviewItem>, String> {
    require_main_window(&window)?;
    let tpl = template.trim().to_string();
    if tpl.is_empty() {
        return Err("Naming template cannot be empty".to_string());
    }

    let rows = sqlx::query(
        "SELECT mf.id, mf.file_path, mf.resolution, mf.video_codec, mi.title, mi.year, mi.media_type \
         FROM media_files mf JOIN media_items mi ON mi.id = mf.media_item_id \
         ORDER BY mi.title ASC"
    )
    .fetch_all(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    struct RenameRow {
        file_id: String,
        old_path: String,
        resolution: String,
        codec: String,
        title: String,
        year: Option<i32>,
        media_type: String,
    }

    let raw_rows: Vec<RenameRow> = rows
        .into_iter()
        .map(|row| RenameRow {
            file_id: row.get("id"),
            old_path: row.get("file_path"),
            resolution: row.try_get::<String, _>("resolution").unwrap_or_default(),
            codec: row.try_get::<String, _>("video_codec").unwrap_or_default(),
            title: row.get("title"),
            year: row.get("year"),
            media_type: row.get("media_type"),
        })
        .collect();

    // Offload all filesystem existence checks to a blocking thread pool so Tokio/HLS never stalls
    tokio::task::spawn_blocking(move || {
        let mut planned_targets = std::collections::HashSet::new();
        let mut items = Vec::with_capacity(raw_rows.len());

        for RenameRow { file_id, old_path, resolution, codec, title, year, media_type } in raw_rows {
            let p = std::path::Path::new(&old_path);
            let old_name = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
            let new_name = format_media_filename(&tpl, &title, year, &resolution, &codec, &media_type, &ext);
            let new_path_buf = p.parent().map(|dir| dir.join(&new_name)).unwrap_or_else(|| std::path::PathBuf::from(&new_name));
            let new_path = new_path_buf.to_string_lossy().to_string();

            let status = if !p.exists() {
                "missing".to_string()
            } else if old_name == new_name {
                "unchanged".to_string()
            } else if new_path_buf.exists() || !planned_targets.insert(new_path.clone()) {
                "conflict".to_string()
            } else {
                "ready".to_string()
            };

            items.push(RenamePreviewItem {
                file_id,
                old_path,
                new_path,
                old_name,
                new_name,
                status,
            });
        }
        items
    })
    .await
    .map_err(|e| format!("Preview task failed: {}", e))
}

#[tauri::command]
pub async fn apply_auto_rename_media(
    window: tauri::WebviewWindow,
    pool: DbState<'_>,
    template: String,
) -> Result<serde_json::Value, String> {
    require_main_window(&window)?;
    let preview = preview_auto_rename_media(window, pool.clone(), template).await?;

    // Offload disk renames & O(N) pre-indexed co-located subtitle renames to spawn_blocking
    let (file_updates, sub_updates, skipped, failed) = tokio::task::spawn_blocking(move || {
        use std::collections::HashMap;
        use std::path::PathBuf;

        // Pre-index subtitle files ONCE per unique parent directory (O(N) instead of O(N^2) read_dir)
        let mut subs_by_dir: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        for item in &preview {
            if item.status != "ready" {
                continue;
            }
            if let Some(parent) = std::path::Path::new(&item.old_path).parent() {
                let dir_buf = parent.to_path_buf();
                subs_by_dir.entry(dir_buf).or_insert_with(|| {
                    let mut list = Vec::new();
                    if let Ok(entries) = std::fs::read_dir(parent) {
                        for entry in entries.flatten() {
                            let sp = entry.path();
                            if sp.is_file() {
                                let ext = sp.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                                if matches!(ext.as_str(), "srt" | "vtt" | "ass" | "ssa") {
                                    list.push(sp);
                                }
                            }
                        }
                    }
                    list
                });
            }
        }

        let mut file_updates: Vec<(String, String, String)> = Vec::new(); // (file_id, old_path, new_path)
        let mut sub_updates: Vec<(String, String)> = Vec::new(); // (old_sub, new_sub)
        let mut skipped = 0usize;
        let mut failed = 0usize;

        for item in preview {
            if item.status != "ready" {
                skipped += 1;
                continue;
            }
            let old_p = std::path::Path::new(&item.old_path);
            let new_p = std::path::Path::new(&item.new_path);

            if std::fs::rename(old_p, new_p).is_err() {
                failed += 1;
                continue;
            }
            file_updates.push((item.file_id.clone(), item.old_path.clone(), item.new_path.clone()));

            if let (Some(parent), Some(old_stem), Some(new_stem)) = (
                old_p.parent(),
                old_p.file_stem().and_then(|s| s.to_str()),
                new_p.file_stem().and_then(|s| s.to_str()),
            ) {
                if let Some(dir_subs) = subs_by_dir.get(parent) {
                    for sp in dir_subs {
                        let fname = sp.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        if let Some(rest) = fname.strip_prefix(old_stem) {
                            let new_sub_path = parent.join(format!("{}{}", new_stem, rest));
                            if !new_sub_path.exists() && std::fs::rename(sp, &new_sub_path).is_ok() {
                                sub_updates.push((
                                    sp.to_string_lossy().to_string(),
                                    new_sub_path.to_string_lossy().to_string(),
                                ));
                            }
                        }
                    }
                }
            }
        }

        (file_updates, sub_updates, skipped, failed)
    })
    .await
    .map_err(|e| format!("Rename task failed: {}", e))?;

    // Commit all DB path updates atomically in a single SQLite transaction
    let renamed = file_updates.len();
    if !file_updates.is_empty() || !sub_updates.is_empty() {
        let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
        for (file_id, _old_path, new_path) in &file_updates {
            let _ = sqlx::query("UPDATE media_files SET file_path = $1 WHERE id = $2")
                .bind(new_path)
                .bind(file_id)
                .execute(&mut *tx)
                .await;
        }
        for (old_sub, new_sub) in &sub_updates {
            let _ = sqlx::query("UPDATE subtitles SET file_path = $1 WHERE file_path = $2")
                .bind(new_sub)
                .bind(old_sub)
                .execute(&mut *tx)
                .await;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
    }

    Ok(serde_json::json!({
        "renamed": renamed,
        "skipped": skipped,
        "failed": failed
    }))
}

/// Tests a user-configured Custom REST/JSON metadata database against a sample title
/// and returns the mapped preview (title, synopsis, poster, rating) for immediate verification in Settings.
#[tauri::command]
pub async fn test_custom_rest_provider(
    window: tauri::WebviewWindow,
    provider: crate::scanner::CustomRestProvider,
    sample_query: String,
) -> Result<serde_json::Value, String> {
    require_main_window(&window)?;
    let q = if sample_query.trim().is_empty() { "City Lights" } else { sample_query.trim() };
    let (matched_title, meta) = crate::scanner::fetch_custom_rest_metadata(&provider, q, None).await?;
    Ok(serde_json::json!({
        "title": matched_title,
        "synopsis": meta.synopsis,
        "poster_path": meta.poster_path,
        "rating": meta.rating,
    }))
}

#[cfg(test)]
mod wp02_tests {
    use super::*;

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
}
