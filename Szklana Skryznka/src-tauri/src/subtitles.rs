use tauri::Manager;
use crate::commands::player_app_handle;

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
pub(crate) fn srt_to_webvtt_shifted(raw: &str, offset_sec: f64) -> String {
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

/// Reads a subtitle file safely, enforcing canonical regular file, allowed subtitle extension,
/// and a strict 5 MB read cap, while supporting UTF-8 (with BOM) and Latin-1 / Windows-1252.
pub(crate) fn read_subtitle_file_tolerant(path: &std::path::Path) -> Result<String, String> {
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

pub(crate) fn is_text_subtitle_codec(codec: &str) -> bool {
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
pub(crate) async fn extract_embedded_subtitle_cached(path: &str, idx: usize) -> Result<String, String> {
    use sha2::{Digest, Sha256};

    let file_size = tokio::fs::metadata(path).await.map(|m| m.len()).unwrap_or(0);
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    hasher.update(file_size.to_le_bytes());
    hasher.update(idx.to_le_bytes());
    let cache_key = format!("{:x}", hasher.finalize());
    let short_key = cache_key[..24].to_string();

    let cache_dir = resolve_subtitle_cache_dir();
    let cache_file = cache_dir.join(format!("{}.srt", short_key));

    // Fast path: already cached on disk
    if let Ok(cached) = tokio::fs::read_to_string(&cache_file).await {
        if !cached.trim().is_empty() {
            return Ok(cached);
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
    if let Ok(cached) = tokio::fs::read_to_string(&cache_file).await {
        if !cached.trim().is_empty() {
            return Ok(cached);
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
                let _ = tokio::fs::write(&cache_file, &text).await;
                prune_subtitle_cache_dir(&cache_dir);
                return Ok(text);
            }
        }
    }

    Err(format!("Could not extract text subtitle stream 0:s:{} from {}", idx, path))
}

#[cfg(test)]
mod subtitle_tests {
    use super::*;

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
}
