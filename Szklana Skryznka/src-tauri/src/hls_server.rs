use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use sqlx::SqlitePool;
use tauri::Manager;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::commands::{
    get_now_playing_json, now_playing_global, now_playing_sub_paths, player_app_handle,
};
use crate::os_icons::active_theme_icon_bytes;
use crate::subtitles::{
    extract_embedded_subtitle_cached, read_subtitle_file_tolerant, srt_to_webvtt_shifted,
};
use crate::transcoder::{start_transcode, TranscoderState};

/// Minimal percent-encode for filesystem paths in query strings (no external deps).
pub(crate) fn urlencoding_simple(s: &str) -> String {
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
pub(crate) fn percent_decode_simple(s: &str) -> String {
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
async fn validate_registered_media_file(
    raw_path: &str,
    allowed_extensions: &[&str],
) -> Option<(std::path::PathBuf, String)> {
    if raw_path.is_empty() || raw_path.contains("..") {
        return None;
    }
    let ext = raw_path.rsplit('.').next().unwrap_or("").to_lowercase();
    if !allowed_extensions.contains(&ext.as_str()) {
        return None;
    }
    let canonical = tokio::fs::canonicalize(raw_path).await.ok()?;
    let meta = tokio::fs::metadata(&canonical).await.ok()?;
    if !meta.is_file() {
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
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_files WHERE file_path = $1 OR file_path = $2"
    )
    .bind(raw_path)
    .bind(&canonical_str)
    .fetch_one(&pool)
    .await
    .unwrap_or(0);
    if count > 0 {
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

/// Allowlist-based CORS origin resolver for the local HTTP/HLS server (no wildcard `*`).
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
/// or `range_end >= file_size`.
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

/// Async poster path validator (avoids blocking Tokio workers on concurrent `/api/poster` loads).
async fn validate_poster_path_async(raw_target: &str, posters_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    if raw_target.contains("..") {
        return None;
    }
    let lower = raw_target.to_lowercase();
    if !(lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png") || lower.ends_with(".webp")) {
        return None;
    }
    let canon_dir = tokio::fs::canonicalize(posters_dir).await.ok()?;
    let canon_target = tokio::fs::canonicalize(raw_target).await.ok()?;
    let meta = tokio::fs::metadata(&canon_target).await.ok()?;
    if canon_target.starts_with(&canon_dir) && meta.is_file() {
        Some(canon_target)
    } else {
        None
    }
}

/// Canonicalize and validate that a requested poster image resides strictly inside `posters_dir`
/// and has an allowed image extension (sync helper retained for unit tests).
#[cfg(test)]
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

struct ConnGuard(Arc<AtomicUsize>);
impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Starts the async Tokio HTTP/HLS server on `127.0.0.1:8098`.
/// Uses lightweight Tokio tasks (`tokio::spawn`) and async `tokio::io::copy` streaming
/// instead of OS threads per connection.
pub fn start_hls_server(hls_dir: std::path::PathBuf) {
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind("127.0.0.1:8098").await {
            Ok(l) => l,
            Err(e) => {
                tracing::error!("Failed to bind async HLS CORS proxy server: {}", e);
                return;
            }
        };

        let active_conns = Arc::new(AtomicUsize::new(0));

        loop {
            let (mut stream, _) = match listener.accept().await {
                Ok(pair) => pair,
                Err(_) => continue,
            };

            let prev = active_conns.fetch_add(1, Ordering::SeqCst);
            if prev >= MAX_CONCURRENT_HTTP_CONNS {
                active_conns.fetch_sub(1, Ordering::SeqCst);
                let _ = stream
                    .write_all(b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }

            let hls_dir = hls_dir.clone();
            let conn_counter = Arc::clone(&active_conns);
            tauri::async_runtime::spawn(async move {
                let _conn_guard = ConnGuard(conn_counter);
                handle_http_connection(stream, hls_dir).await;
            });
        }
    });
}

async fn handle_http_connection(mut stream: TcpStream, hls_dir: std::path::PathBuf) {
    let mut buffer = [0u8; 16384];
    let mut total_read = 0usize;
    let read_res = tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            if total_read >= buffer.len() {
                return Err(true); // 431 header too large
            }
            match stream.read(&mut buffer[total_read..]).await {
                Ok(0) => return Ok(()),
                Ok(n) => {
                    total_read += n;
                    if buffer[..total_read].windows(4).any(|w| w == b"\r\n\r\n") {
                        return Ok(());
                    }
                }
                Err(_) => return Err(false),
            }
        }
    })
    .await;

    if let Ok(Err(true)) = read_res {
        let _ = stream
            .write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    if total_read == 0 {
        return;
    }

    let req = String::from_utf8_lossy(&buffer[..total_read]);
    if !is_allowed_local_host(&req) {
        let _ = stream
            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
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
    let raw_path = parts[1];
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
        let _ = stream.write_all(response.as_bytes()).await;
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
            cors_origin,
            bytes.len()
        );
        let _ = stream.write_all(headers.as_bytes()).await;
        if !is_head {
            let _ = stream.write_all(bytes).await;
        }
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
            cors_origin,
            bytes.len()
        );
        let _ = stream.write_all(headers.as_bytes()).await;
        if !is_head {
            let _ = stream.write_all(&bytes).await;
        }
        return;
    }

    // Endpoint P: Browser Player Page
    if path == "/player" || path == "/player/" {
        let html: &str = include_str!("../assets/player.html");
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
            cors_origin,
            bytes.len()
        );
        let _ = stream.write_all(headers.as_bytes()).await;
        if !is_head {
            let _ = stream.write_all(bytes).await;
        }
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
            cors_origin,
            bytes.len()
        );
        let _ = stream.write_all(headers.as_bytes()).await;
        if !is_head {
            let _ = stream.write_all(bytes).await;
        }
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
        let validated_opt = match file_path_opt {
            Some(p) => validate_poster_path_async(&p, &posters_dir).await,
            None => None,
        };
        let loaded = match validated_opt {
            Some(fp) => tokio::fs::read(&fp).await.ok().map(|b| (fp, b)),
            None => None,
        };
        match loaded {
            Some((fp, bytes)) => {
                let lower = fp.to_string_lossy().to_lowercase();
                let mime = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                    "image/jpeg"
                } else if lower.ends_with(".png") {
                    "image/png"
                } else if lower.ends_with(".webp") {
                    "image/webp"
                } else {
                    "image/jpeg"
                };
                let headers = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Access-Control-Allow-Origin: {}\r\n\
                     Vary: Origin\r\n\
                     Content-Type: {}\r\n\
                     Content-Length: {}\r\n\
                     Cache-Control: public, max-age=3600\r\n\
                     Connection: close\r\n\r\n",
                    cors_origin,
                    mime,
                    bytes.len()
                );
                let _ = stream.write_all(headers.as_bytes()).await;
                if !is_head {
                    let _ = stream.write_all(&bytes).await;
                }
            }
            None => {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            }
        }
        return;
    }

    // Endpoint P4: /api/subtitle?id=<sub_id> — serves active item's subtitle as time-shifted WebVTT
    if path == "/api/subtitle" {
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
        let sub_path_opt = sub_id_opt.as_ref().and_then(|id| {
            now_playing_sub_paths()
                .lock()
                .ok()
                .and_then(|m| m.get(id).cloned())
        });
        let offset_sec = now_playing_global()
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|info| info.position))
            .unwrap_or(0.0);

        // Apply calibrated/auto-synced subtitle offset from SQLite when available
        let sync_offset_sec: f64 = if let Some(ref sid) = sub_id_opt {
            if !sid.starts_with("embedded_") {
                if let Some(app_h) = player_app_handle().lock().ok().and_then(|h| h.clone()) {
                    if let Some(pool) = app_h.try_state::<SqlitePool>() {
                        let ms: Option<i64> = sqlx::query_scalar(
                            "SELECT sync_offset_ms FROM subtitles WHERE id = $1 LIMIT 1"
                        )
                        .bind(sid)
                        .fetch_optional(&*pool)
                        .await
                        .ok()
                        .flatten()
                        .flatten();
                        ms.unwrap_or(0) as f64 / 1000.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                }
            } else {
                0.0
            }
        } else {
            0.0
        };

        let raw_sub_opt: Option<String> = match sub_path_opt {
            Some(p) => {
                if let Some(rest) = p.strip_prefix("embedded::") {
                    let mut parts = rest.splitn(2, "::");
                    if let (Some(idx_s), Some(vid_path)) = (parts.next(), parts.next()) {
                        if let Ok(idx) = idx_s.parse::<usize>() {
                            extract_embedded_subtitle_cached(vid_path, idx).await.ok()
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    let path_buf = std::path::PathBuf::from(p);
                    tokio::task::spawn_blocking(move || read_subtitle_file_tolerant(&path_buf))
                        .await
                        .ok()
                        .and_then(|r| r.ok())
                }
            }
            None => None,
        };

        match raw_sub_opt {
            Some(raw_sub) => {
                let vtt = srt_to_webvtt_shifted(&raw_sub, offset_sec + sync_offset_sec);
                let bytes = vtt.as_bytes();
                let headers = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Access-Control-Allow-Origin: {}\r\n\
                     Vary: Origin\r\n\
                     Content-Type: text/vtt; charset=utf-8\r\n\
                     Content-Length: {}\r\n\
                     Cache-Control: no-cache\r\n\
                     Connection: close\r\n\r\n",
                    cors_origin,
                    bytes.len()
                );
                let _ = stream.write_all(headers.as_bytes()).await;
                if !is_head {
                    let _ = stream.write_all(bytes).await;
                }
            }
            None => {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            }
        }
        return;
    }

    // Endpoint P5: POST /api/switch-audio?track=<index> — restarts live HLS transcode on selected audio track
    if path == "/api/switch-audio" {
        if method != "POST" {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 405 Method Not Allowed\r\nAllow: POST, OPTIONS\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            return;
        }
        let has_action_hdr = extract_http_header(&req, "X-Szklana-Action")
            .map(|v| v.eq_ignore_ascii_case("switch-audio"))
            .unwrap_or(false);
        if !is_trusted_player_origin(&req) || !has_action_hdr {
            let _ = stream
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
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
                let _ = stream
                    .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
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
                )
                .await;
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
                cors_origin,
                body.len()
            );
            let _ = stream.write_all(headers.as_bytes()).await;
            if !is_head {
                let _ = stream.write_all(body.as_bytes()).await;
            }
        } else {
            let _ = stream
                .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
        }
        return;
    }

    // Endpoint 0: HLS Manifest (.m3u8) Proxy with path cleanup
    if path.ends_with(".m3u8") {
        let file_path = hls_dir.join("stream.m3u8");
        match tokio::fs::read_to_string(&file_path).await {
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
                    cors_origin,
                    bytes.len()
                );
                let _ = stream.write_all(response_headers.as_bytes()).await;
                if !is_head {
                    let _ = stream.write_all(bytes).await;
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
                let _ = stream.write_all(response.as_bytes()).await;
            }
        }
        return;
    }

    // Endpoint 0.1: TS Video Segment Proxy (.ts) with canonical containment check and async streaming
    if path.ends_with(".ts") {
        let rel_filename = path.rsplit('/').next().unwrap_or("stream-00000.ts");
        if rel_filename.contains("..") || rel_filename.contains('\\') || rel_filename.is_empty() {
            let _ = stream
                .write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n")
                .await;
            return;
        }
        let candidate = hls_dir.join(rel_filename);
        let safe_path = match (
            tokio::fs::canonicalize(&hls_dir).await,
            tokio::fs::canonicalize(&candidate).await,
        ) {
            (Ok(canon_dir), Ok(canon_file)) if canon_file.starts_with(&canon_dir) => canon_file,
            _ => {
                let response = format!(
                    "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: {}\r\nVary: Origin\r\nConnection: close\r\n\r\n",
                    cors_origin
                );
                let _ = stream.write_all(response.as_bytes()).await;
                return;
            }
        };

        let mut seg_file = match tokio::fs::File::open(&safe_path).await {
            Ok(f) => f,
            Err(_) => {
                let response = format!(
                    "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: {}\r\nVary: Origin\r\nConnection: close\r\n\r\n",
                    cors_origin
                );
                let _ = stream.write_all(response.as_bytes()).await;
                return;
            }
        };
        let seg_meta = seg_file.metadata().await.ok();
        let seg_len = seg_meta
            .as_ref()
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .unwrap_or(0);
        if seg_len == 0 {
            let response = format!(
                "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: {}\r\nVary: Origin\r\nConnection: close\r\n\r\n",
                cors_origin
            );
            let _ = stream.write_all(response.as_bytes()).await;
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

        let _ = stream.write_all(response_headers.as_bytes()).await;
        if !is_head {
            let _ = tokio::io::copy(&mut seg_file, &mut stream).await;
        }
        return;
    }

    // Endpoint 1: Direct Local Media File Proxy with safe HTTP Byte-Range support & async streaming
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
        let validated = match target_path_opt {
            Some(p) => validate_registered_media_file(&p, DIRECT_MEDIA_EXTS).await,
            None => None,
        };
        let (canonical_path, ext) = match validated {
            Some(v) => v,
            None => {
                let _ = stream
                    .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                return;
            }
        };
        let mut file = match tokio::fs::File::open(&canonical_path).await {
            Ok(f) => f,
            Err(_) => {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
                return;
            }
        };

        let file_size = file.metadata().await.map(|m| m.len()).unwrap_or(0);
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
                let _ = stream.write_all(response.as_bytes()).await;
                return;
            }
        };

        let (range_start, range_end, is_range) = match parsed_range {
            Some((s, e)) => (s, e, true),
            None => (0, file_size.saturating_sub(1), false),
        };

        if file.seek(std::io::SeekFrom::Start(range_start)).await.is_err() {
            return;
        }

        let content_length = if file_size > 0 {
            range_end - range_start + 1
        } else {
            0
        };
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

        if stream.write_all(response_headers.as_bytes()).await.is_err() {
            return;
        }

        if !is_head && content_length > 0 {
            let mut limited = file.take(content_length);
            let _ = tokio::io::copy(&mut limited, &mut stream).await;
        }
        return;
    }

    // All other routes are rejected (no generic filesystem fallback — prevents path traversal)
    let _ = stream
        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        .await;
}

#[cfg(test)]
mod hls_server_tests {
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
        assert_eq!(parse_byte_range("Range: bytes=500-100\r\n", 1000), Err(()));
        assert_eq!(parse_byte_range("Range: bytes=1000-1200\r\n", 1000), Err(()));
        assert_eq!(parse_byte_range("Range: bytes=100-999999\r\n", 1000), Ok(Some((100, 999))));
        assert_eq!(parse_byte_range("Range: bytes=250-\r\n", 1000), Ok(Some((250, 999))));
        assert_eq!(parse_byte_range("Range: bytes=-200\r\n", 1000), Ok(Some((800, 999))));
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
    fn csrf_header_and_origin_validation() {
        let valid_req = "POST /api/switch-audio?track=1 HTTP/1.1\r\nOrigin: http://127.0.0.1:8098\r\nx-szklana-action: switch-audio\r\n\r\n";
        assert!(is_trusted_player_origin(valid_req));
        assert_eq!(extract_http_header(valid_req, "X-Szklana-Action"), Some("switch-audio"));

        let evil_req = "POST /api/switch-audio?track=1 HTTP/1.1\r\nOrigin: https://evil.example\r\nX-Szklana-Action: switch-audio\r\n\r\n";
        assert!(!is_trusted_player_origin(evil_req));

        let no_origin_req = "POST /api/switch-audio?track=1 HTTP/1.1\r\nX-Szklana-Action: switch-audio\r\n\r\n";
        assert!(!is_trusted_player_origin(no_origin_req));
    }

    #[tokio::test]
    async fn host_header_blocks_dns_rebinding_and_utf8_percent_decode_works() {
        assert!(is_allowed_local_host("GET /api/now-playing HTTP/1.1\r\nHost: 127.0.0.1:8098\r\n\r\n"));
        assert!(is_allowed_local_host("GET /api/now-playing HTTP/1.1\r\nHost: localhost:8098\r\n\r\n"));
        assert!(!is_allowed_local_host("GET /api/now-playing HTTP/1.1\r\nHost: attacker.evil:8098\r\n\r\n"));
        assert_eq!(percent_decode_simple("%C3%89t%C3%A9+2026"), "Été+2026");
        assert!(validate_registered_media_file("/tmp/app.ts", &["mkv", "mp4"]).await.is_none());
        assert!(validate_registered_media_file("/etc/../etc/passwd.mp4", &["mkv", "mp4"]).await.is_none());
    }
}
