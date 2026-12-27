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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AutoSyncResult {
    pub offset_ms: i64,
    pub confidence: f64,
    pub method: String,
    pub applied: bool,
}

/// Parses SRT or WebVTT content into sorted `(start_sec, end_sec)` speech intervals.
pub(crate) fn parse_subtitle_intervals(raw: &str) -> Vec<(f64, f64)> {
    let text = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut intervals = Vec::new();
    for block in text.split("\n\n") {
        let Some(ts_line) = block.lines().find(|l| l.contains("-->")) else {
            continue;
        };
        let mut lr = ts_line.splitn(2, "-->");
        let (Some(start_raw), Some(end_rest)) = (lr.next(), lr.next()) else {
            continue;
        };
        let end_token = end_rest.split_whitespace().next().unwrap_or("");
        if let (Some(s), Some(e)) = (parse_vtt_ts_secs(start_raw), parse_vtt_ts_secs(end_token)) {
            if e > s && e - s < 30.0 {
                intervals.push((s, e));
            }
        }
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    intervals
}

/// Cross-correlates a reference speech-activity timeline (`ref_intervals`) against an
/// external subtitle timeline (`sub_intervals`) over `±max_lag_sec` using packed `u64`
/// bitsets + hardware `count_ones()` (`popcnt`) for ~64x faster correlation (<0.5 ms).
pub(crate) fn correlate_speech_timelines(
    ref_intervals: &[(f64, f64)],
    sub_intervals: &[(f64, f64)],
    max_lag_sec: f64,
) -> (i64, f64) {
    if ref_intervals.len() < 8 || sub_intervals.len() < 8 {
        return (0, 0.0);
    }

    const WINDOW_SEC: f64 = 1200.0;
    const STEP_MS: usize = 50;
    const BINS_PER_SEC: usize = 1000 / STEP_MS; // 20 bins/sec
    const NUM_BINS: usize = (WINDOW_SEC as usize) * BINS_PER_SEC; // 24,000 bins
    const NUM_WORDS: usize = NUM_BINS.div_ceil(64); // 375 u64 words

    let pack_bits = |intervals: &[(f64, f64)]| -> (Vec<u64>, u32) {
        let mut bits = vec![0u64; NUM_WORDS];
        for &(s, e) in intervals {
            if s >= WINDOW_SEC {
                break;
            }
            let b0 = ((s.max(0.0) * BINS_PER_SEC as f64) as usize).min(NUM_BINS);
            let b1 = ((e.min(WINDOW_SEC) * BINS_PER_SEC as f64) as usize).min(NUM_BINS);
            for b in b0..b1 {
                bits[b >> 6] |= 1u64 << (b & 63);
            }
        }
        let ones: u32 = bits.iter().map(|w| w.count_ones()).sum();
        (bits, ones)
    };

    let (ref_bits, ref_ones) = pack_bits(ref_intervals);
    let (sub_bits, sub_ones) = pack_bits(sub_intervals);
    if ref_ones < 40 || sub_ones < 40 {
        return (0, 0.0);
    }

    // Score dot product of ref_bits[i] & sub_bits[i + lag] using 64-bit word shifts + popcnt
    let score_shifted = |a: &[u64], b: &[u64], shift: usize| -> f64 {
        let word_shift = shift >> 6;
        let bit_shift = shift & 63;
        if word_shift >= NUM_WORDS {
            return 0.0;
        }
        let mut dot = 0u64;
        if bit_shift == 0 {
            for i in 0..(NUM_WORDS - word_shift) {
                dot += (a[i] & b[i + word_shift]).count_ones() as u64;
            }
        } else {
            let inv = 64 - bit_shift;
            let limit = NUM_WORDS - word_shift;
            for i in 0..limit {
                let lo = b[i + word_shift] >> bit_shift;
                let hi = if i + word_shift + 1 < NUM_WORDS {
                    b[i + word_shift + 1] << inv
                } else {
                    0
                };
                dot += (a[i] & (lo | hi)).count_ones() as u64;
            }
        }
        dot as f64
    };

    let score_lag = |lag: isize| -> f64 {
        if lag >= 0 {
            score_shifted(&ref_bits, &sub_bits, lag as usize)
        } else {
            score_shifted(&sub_bits, &ref_bits, (-lag) as usize)
        }
    };

    let max_lag_bins = (max_lag_sec * BINS_PER_SEC as f64).round() as isize;

    // 1. Coarse pass: every 5 bins (250 ms)
    let mut coarse_scores: Vec<(isize, f64)> = Vec::new();
    let mut lag = -max_lag_bins;
    while lag <= max_lag_bins {
        coarse_scores.push((lag, score_lag(lag)));
        lag += 5;
    }

    if coarse_scores.is_empty() {
        return (0, 0.0);
    }

    let n = coarse_scores.len() as f64;
    let mean = coarse_scores.iter().map(|(_, s)| *s).sum::<f64>() / n;
    let var = coarse_scores
        .iter()
        .map(|(_, s)| {
            let d = *s - mean;
            d * d
        })
        .sum::<f64>()
        / n;
    let std_dev = var.sqrt().max(1.0);

    let &(best_coarse_lag, _) = coarse_scores
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();

    // 2. Fine pass: 50 ms step within ±10 bins (±500 ms) of best coarse peak
    let mut best_lag = best_coarse_lag;
    let mut best_score = f64::NEG_INFINITY;
    for fine_lag in (best_coarse_lag - 10).max(-max_lag_bins)..=(best_coarse_lag + 10).min(max_lag_bins) {
        let sc = score_lag(fine_lag);
        if sc > best_score {
            best_score = sc;
            best_lag = fine_lag;
        }
    }

    let z_score = (best_score - mean) / std_dev;
    let offset_ms = (best_lag as i64) * (STEP_MS as i64);
    (offset_ms, z_score)
}

/// Extracts approximate speech-activity intervals from the first 6 minutes of audio
/// using low-priority mono 8 kHz FFmpeg `silencedetect` so live playback is never starved.
async fn extract_audio_speech_intervals(file_path: &str) -> Result<Vec<(f64, f64)>, String> {
    let ffmpeg = crate::media_engine::find_ffmpeg();
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.kill_on_drop(true);
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-threads", "2",
        "-t", "360",
        "-i", file_path,
        "-map", "0:a:0",
        "-vn",
        "-sn",
        "-ac", "1",
        "-ar", "8000",
        "-af", "silencedetect=noise=-32dB:d=0.35",
        "-f", "null",
        "-",
    ]);

    let output = tokio::time::timeout(std::time::Duration::from_secs(20), cmd.output())
        .await
        .map_err(|_| "Audio VAD silencedetect timed out".to_string())?
        .map_err(|e| format!("Audio VAD ffmpeg failed: {}", e))?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    static RE_SILENCE_START: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static RE_SILENCE_END: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re_start = RE_SILENCE_START.get_or_init(|| regex::Regex::new(r"silence_start:\s*([0-9.]+)").unwrap());
    let re_end = RE_SILENCE_END.get_or_init(|| regex::Regex::new(r"silence_end:\s*([0-9.]+)").unwrap());

    let mut silences: Vec<(f64, f64)> = Vec::new();
    let mut cur_start: Option<f64> = None;
    for line in stderr.lines() {
        if let Some(c) = re_start.captures(line) {
            if let Ok(t) = c[1].parse::<f64>() {
                cur_start = Some(t);
            }
        } else if let Some(c) = re_end.captures(line) {
            if let Ok(t) = c[1].parse::<f64>() {
                let s = cur_start.take().unwrap_or(0.0);
                if t > s {
                    silences.push((s, t));
                }
            }
        }
    }

    // Invert silence spans into speech/active-audio spans
    let mut speech: Vec<(f64, f64)> = Vec::new();
    let mut cursor = 0.0_f64;
    for (s_start, s_end) in silences {
        if s_start > cursor + 0.15 {
            speech.push((cursor, s_start));
        }
        cursor = s_end.max(cursor);
    }
    if cursor < 360.0 {
        speech.push((cursor, 360.0));
    }
    Ok(speech)
}

/// Confidence-gated Subtitle Auto-Sync command:
/// - Embedded MKV tracks -> 0 ms (already frame-locked)
/// - Cached external `.srt` -> returns stored `subtitles.sync_offset_ms` immediately
/// - Tier 1: Cross-correlates external `.srt` against any embedded text subtitle track (<10 ms, gated at z >= 4.5)
/// - Tier 2: Falls back to FFmpeg audio `silencedetect` speech-activity correlation (gated at z >= 4.0)
/// - Low-confidence results leave offset at 0 ms so good subtitles are never degraded.
#[tauri::command]
pub async fn auto_sync_subtitle(
    pool: crate::commands::DbState<'_>,
    subtitle_id: String,
    file_path: String,
    force_recompute: Option<bool>,
) -> Result<AutoSyncResult, String> {
    if subtitle_id.starts_with("embedded_") || subtitle_id.starts_with("embedded::") {
        return Ok(AutoSyncResult {
            offset_ms: 0,
            confidence: 10.0,
            method: "embedded".to_string(),
            applied: true,
        });
    }

    let row: Option<(String, Option<i64>)> = sqlx::query_as(
        "SELECT file_path, sync_offset_ms FROM subtitles WHERE id = $1 LIMIT 1"
    )
    .bind(&subtitle_id)
    .fetch_optional(&*pool)
    .await
    .map_err(|e| e.to_string())?;

    let Some((sub_file_path, cached_offset)) = row else {
        return Ok(AutoSyncResult {
            offset_ms: 0,
            confidence: 0.0,
            method: "not_found".to_string(),
            applied: false,
        });
    };

    if !force_recompute.unwrap_or(false) {
        if let Some(ms) = cached_offset {
            return Ok(AutoSyncResult {
                offset_ms: ms,
                confidence: 10.0,
                method: "cached".to_string(),
                applied: true,
            });
        }
    }

    let sub_path_buf = std::path::PathBuf::from(&sub_file_path);
    let raw_sub = tokio::task::spawn_blocking(move || read_subtitle_file_tolerant(&sub_path_buf))
        .await
        .map_err(|e| format!("Subtitle read task error: {}", e))??;
    let sub_intervals = parse_subtitle_intervals(&raw_sub);
    if sub_intervals.len() < 8 {
        return Ok(AutoSyncResult {
            offset_ms: 0,
            confidence: 0.0,
            method: "too_few_cues".to_string(),
            applied: false,
        });
    }

    // Tier 1: Reference embedded text subtitle track (fast & highest accuracy, offloaded to spawn_blocking)
    if let Ok(info) = crate::media_engine::probe_universal_media(&file_path).await {
        if let Some(ref_stream) = info.subtitle_streams.iter().find(|s| is_text_subtitle_codec(&s.codec_name)) {
            if let Ok(ref_raw) = extract_embedded_subtitle_cached(&file_path, ref_stream.subtitle_stream_index).await {
                let sub_clone = sub_intervals.clone();
                if let Ok((offset_ms, confidence)) = tokio::task::spawn_blocking(move || {
                    let ref_intervals = parse_subtitle_intervals(&ref_raw);
                    correlate_speech_timelines(&ref_intervals, &sub_clone, 45.0)
                }).await {
                    if confidence >= 4.5 {
                        let _ = sqlx::query("UPDATE subtitles SET sync_offset_ms = $1 WHERE id = $2")
                            .bind(offset_ms)
                            .bind(&subtitle_id)
                            .execute(&*pool)
                            .await;
                        return Ok(AutoSyncResult {
                            offset_ms,
                            confidence,
                            method: "reference_track".to_string(),
                            applied: true,
                        });
                    }
                }
            }
        }
    }

    // Tier 2: Audio speech-activity (silencedetect) cross-correlation (offloaded to spawn_blocking)
    if let Ok(speech_intervals) = extract_audio_speech_intervals(&file_path).await {
        if let Ok((offset_ms, confidence)) = tokio::task::spawn_blocking(move || {
            correlate_speech_timelines(&speech_intervals, &sub_intervals, 45.0)
        }).await {
            if confidence >= 4.0 {
                let _ = sqlx::query("UPDATE subtitles SET sync_offset_ms = $1 WHERE id = $2")
                    .bind(offset_ms)
                    .bind(&subtitle_id)
                    .execute(&*pool)
                    .await;
                return Ok(AutoSyncResult {
                    offset_ms,
                    confidence,
                    method: "audio_vad".to_string(),
                    applied: true,
                });
            }
        }
    }

    // Low confidence: store 0 so we don't re-run FFmpeg on every switch, and leave subtitles untouched
    let _ = sqlx::query("UPDATE subtitles SET sync_offset_ms = 0 WHERE id = $1")
        .bind(&subtitle_id)
        .execute(&*pool)
        .await;
    Ok(AutoSyncResult {
        offset_ms: 0,
        confidence: 0.0,
        method: "low_confidence".to_string(),
        applied: false,
    })
}

/// Persists a user's manual subtitle timing adjustment (`-100ms` / `+100ms` / `Reset`) in SQLite.
#[tauri::command]
pub async fn save_subtitle_offset(
    pool: crate::commands::DbState<'_>,
    subtitle_id: String,
    offset_ms: i64,
) -> Result<(), String> {
    if subtitle_id.starts_with("embedded_") || subtitle_id.starts_with("embedded::") {
        return Ok(());
    }
    let clamped = offset_ms.clamp(-120_000, 120_000);
    sqlx::query("UPDATE subtitles SET sync_offset_ms = $1 WHERE id = $2")
        .bind(clamped)
        .bind(&subtitle_id)
        .execute(&*pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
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

    #[test]
    fn correlate_speech_timelines_recovers_exact_shift_with_high_confidence() {
        // Synthetic dialogue pattern (non-periodic spacing so cross-correlation has a sharp unique peak)
        let ref_intervals: Vec<(f64, f64)> = vec![
            (12.0, 14.5), (19.2, 21.8), (33.0, 36.1), (41.5, 43.0),
            (58.0, 62.2), (71.4, 74.0), (88.9, 92.5), (105.0, 108.4),
            (121.3, 125.0), (144.0, 147.2), (168.5, 171.0), (195.0, 199.5),
        ];
        // External subtitle shifted +3.25s later than the reference
        let sub_intervals: Vec<(f64, f64)> = ref_intervals
            .iter()
            .map(|&(s, e)| (s + 3.25, e + 3.25))
            .collect();

        let (offset_ms, confidence) = correlate_speech_timelines(&ref_intervals, &sub_intervals, 30.0);
        assert!((offset_ms - 3250).abs() <= 50, "expected ~3250ms, got {}ms", offset_ms);
        assert!(confidence >= 4.5, "expected high confidence z >= 4.5, got {}", confidence);
    }
}
