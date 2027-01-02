use chrono::Utc;
use sqlx::{Row, SqlitePool};
use tauri::{Manager, State};
use tracing::info;

use crate::commands::{
    app_language_global, now_playing_sub_paths, player_app_handle, set_now_playing,
    subtitle_style_global, update_subtitle_style_cache, NowPlayingAudioTrack, NowPlayingInfo,
    NowPlayingSubtitle,
};
use crate::hls_server::urlencoding_simple;
use crate::models::Subtitle;
use crate::playout::get_playout_state;
use crate::subtitles::is_text_subtitle_codec;

#[cfg(unix)]
extern crate libc;

pub struct TranscoderState {
    pub process:           tokio::sync::Mutex<Option<tokio::process::Child>>,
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

/// Asynchronously terminates and reaps the active FFmpeg transcoder while holding `state.process.lock()`.
/// Only issues `killpg` when the child is verified still alive and in its own session/PGID, and uses
/// async `child.kill().await` + bounded `child.wait().await` so Tokio worker threads never block.
pub(crate) async fn kill_transcoder_locked(
    proc_lock: &mut Option<tokio::process::Child>,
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
                if let Some(child_pid) = child.id() {
                    if pgid > 1 && pgid == child_pid as libc::pid_t && pgid != parent_pgid {
                        // SAFETY: `pgid` is verified live (`try_wait() == Ok(None)`), equals `child.id()`,
                        // and differs from `parent_pgid`, so `killpg` targets only the child's own group.
                        unsafe {
                            libc::killpg(pgid, libc::SIGKILL);
                        }
                    }
                }
            }
            let _ = child.kill().await;
        }
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await;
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
        kill_transcoder_locked(&mut proc_lock, &state.process_group_id).await;
        let mut file_lock = state.current_file.lock().await;
        *file_lock = None;
    }

    // 3. Clean HLS output directory
    if hls_dir.exists() {
        let _ = tokio::fs::remove_dir_all(&hls_dir).await;
    }
    tokio::fs::create_dir_all(&hls_dir).await.map_err(|e| e.to_string())?;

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

    // 5. Read resolution & hls_quality preset from SQLite (<1ms) so FFmpeg launches immediately;
    //    probe audio/subtitle streams concurrently in the background while FFmpeg encodes segment 0.
    let (is_4k, hls_quality): (bool, String) = {
        let pool = app_handle.state::<SqlitePool>();
        let res_str: Option<String> = sqlx::query_scalar(
            "SELECT resolution FROM media_files WHERE file_path = $1 LIMIT 1"
        )
        .bind(&file_path)
        .fetch_optional(&*pool)
        .await
        .unwrap_or(None);
        let is_4k = res_str
            .as_deref()
            .map(|r| r.contains("2160") || r.eq_ignore_ascii_case("4K"))
            .unwrap_or(false);
        let quality = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = 'hls_quality'")
            .fetch_optional(&*pool)
            .await
            .unwrap_or(None)
            .unwrap_or_else(|| "standard".to_string());
        (is_4k, quality)
    };

    let probe_path_clone = file_path.clone();
    let media_info_task = tokio::spawn(async move {
        crate::media_engine::probe_universal_media(&probe_path_clone).await.ok()
    });

    let segment_path_pattern = hls_dir.join("stream-%05d.ts").to_string_lossy().to_string();
    let m3u8_path_str = m3u8_path.to_string_lossy().to_string();

    // 6. Build ffmpeg args — `-readrate 1 -readrate_initial_burst 12 -readrate_catchup 1.5`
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
        "-accurate_seek".into(),
        "-ss".into(), format!("{:.3}", start_time_sec),
        "-i".into(), file_path.clone(),
    ];
    if let Some(audio_idx) = audio_track_index {
        args.extend([
            "-map".into(), "0:v:0".into(),
            "-map".into(), format!("0:a:{}", audio_idx),
            "-sn".into(),
        ]);
    } else {
        args.extend([
            "-map".into(), "0:v:0".into(),
            "-map".into(), "0:a:0?".into(),
            "-sn".into(),
        ]);
    }
    let hw_enc = crate::media_engine::detect_hw_h264_encoder();
    let push_h264_args = |args: &mut Vec<String>, target_br: &str, max_br: &str, buf_sz: &str, scale_vf: Option<&str>| {
        match hw_enc {
            Some("h264_videotoolbox") => {
                args.extend([
                    "-c:v".into(), "h264_videotoolbox".into(),
                    "-allow_sw".into(), "1".into(),
                    "-pix_fmt".into(), "yuv420p".into(),
                    "-profile:v".into(), "high".into(),
                    "-b:v".into(), target_br.into(),
                    "-maxrate".into(), max_br.into(),
                    "-bufsize".into(), buf_sz.into(),
                    "-g".into(), "48".into(),
                ]);
            }
            Some(win_hw) => {
                args.extend([
                    "-c:v".into(), win_hw.into(),
                    "-pix_fmt".into(), "yuv420p".into(),
                    "-b:v".into(), target_br.into(),
                    "-maxrate".into(), max_br.into(),
                    "-bufsize".into(), buf_sz.into(),
                    "-g".into(), "48".into(),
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
                    "-g".into(), "48".into(),
                    "-keyint_min".into(), "48".into(),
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
        "-hls_flags".into(), "independent_segments+delete_segments+temp_file".into(),
        "-hls_segment_filename".into(), segment_path_pattern,
        m3u8_path_str,
    ]);

    info!("start_transcode: launching ffmpeg with args: {:?}", args);

    // 7. Pipe stderr to a log file so we can read it on failure
    let stderr_log = hls_dir.join("ffmpeg_stderr.log");
    let stderr_file = std::fs::File::create(&stderr_log)
        .map(std::process::Stdio::from)
        .unwrap_or_else(|_| std::process::Stdio::null());

    // Spawn async tokio::process::Child in its own process group so we can kill the entire group cleanly.
    let mut cmd = tokio::process::Command::new(&ffmpeg_bin);
    cmd.args(&args)
       .stdout(std::process::Stdio::null())
       .stderr(stderr_file);
    #[cfg(unix)]
    {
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
        if let Some(pid) = child.id() {
            let _ = tokio::fs::write(hls_dir.join("ffmpeg.pid"), pid.to_string()).await;
            #[cfg(unix)]
            {
                // SAFETY: `getpgrp()` is a read-only POSIX syscall with no pointer arguments.
                let parent_pgid = unsafe { libc::getpgrp() };
                let child_pid = pid as libc::pid_t;
                // SAFETY: `getpgid(child_pid)` is a read-only POSIX syscall queried on a just-spawned PID.
                let pgid = unsafe { libc::getpgid(child_pid) };
                let verified_pgid = if pgid > 1 && pgid == child_pid && pgid != parent_pgid {
                    pgid
                } else {
                    0
                };
                state.process_group_id.store(verified_pgid, Ordering::SeqCst);
                info!("start_transcode: ffmpeg pid={} pgid={}", child_pid, verified_pgid);
            }
        }
        let mut proc_lock = state.process.lock().await;
        *proc_lock = Some(child);
        let mut file_lock = state.current_file.lock().await;
        *file_lock = Some(file_path.clone());
        state.playout_start_sec.store(start_time_sec.to_bits(), Ordering::Relaxed);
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
            let mut proc_lock = state.process.lock().await;
            kill_transcoder_locked(&mut proc_lock, &state.process_group_id).await;
            let mut file_lock = state.current_file.lock().await;
            *file_lock = None;
            return Err(format!("ffmpeg HLS stream timed out after 15s. Last output:\n{}", last_lines));
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    state.is_launching.store(false, Ordering::SeqCst);

    // Write now-playing info (including audio tracks & subtitles) to global so the HLS server can serve it
    let media_info = media_info_task.await.ok().flatten();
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
                    let poster_url = active.poster_path.as_ref().map(|p| {
                        format!("/api/poster?path={}", urlencoding_simple(p))
                    });
                    let next_title = ps.next_entry.as_ref().map(|n| n.item_title.clone());
                    let next_year  = ps.next_entry.as_ref().and_then(|n| n.year);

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
        kill_transcoder_locked(&mut proc_lock, &state.process_group_id).await;
        let mut file_lock = state.current_file.lock().await;
        *file_lock = None;
    }

    if let Ok(data_dir) = app_handle.path().app_data_dir() {
        let hls_dir = data_dir.join("hls_out");
        if hls_dir.exists() {
            let _ = tokio::fs::remove_dir_all(&hls_dir).await;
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

#[cfg(test)]
mod transcoder_tests {
    use super::*;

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
}
