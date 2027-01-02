use std::sync::OnceLock;
use serde_json::Value;
use crate::models::{
    AudioStreamInfo, ContainerInfo, MediaFileMetadata, QualityIssue, Recommendation,
    SubtitleStreamInfo, UniversalMediaInfo, VideoQualityScore, VideoStreamInfo,
};

pub fn find_ffprobe() -> &'static str {
    static RESOLVED_FFPROBE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    RESOLVED_FFPROBE
        .get_or_init(|| {
            let sidecar_exe = if cfg!(target_os = "windows") { "ffprobe.exe" } else { "ffprobe" };
            let mut candidates: Vec<std::path::PathBuf> = Vec::new();
            if let Ok(exe) = std::env::current_exe() {
                if let Some(exe_dir) = exe.parent() {
                    candidates.push(exe_dir.join(sidecar_exe));
                }
            }
            for p in ["/opt/homebrew/bin/ffprobe", "/usr/local/bin/ffprobe", "/usr/bin/ffprobe"] {
                candidates.push(std::path::PathBuf::from(p));
            }
            for c in candidates {
                if c.exists() {
                    return c.to_string_lossy().to_string();
                }
            }
            "ffprobe".to_string()
        })
        .as_str()
}

/// Detects whether a hardware H.264 encoder is supported by the bundled/system FFmpeg binary
/// (cached once per process). Returns e.g. `Some("h264_videotoolbox")` on macOS or
/// `Some("h264_nvenc")` / `Some("h264_qsv")` / `Some("h264_mf")` on Windows, or `None` for software `libx264`.
pub fn detect_hw_h264_encoder() -> Option<&'static str> {
    static HW_ENC: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    *HW_ENC.get_or_init(|| {
        let ffmpeg = find_ffmpeg();
        let output = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-encoders"])
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        #[cfg(target_os = "macos")]
        {
            if stdout.contains("h264_videotoolbox") {
                return Some("h264_videotoolbox");
            }
        }
        #[cfg(target_os = "windows")]
        {
            for enc in ["h264_nvenc", "h264_qsv", "h264_mf"] {
                if stdout.contains(enc) {
                    return Some(enc);
                }
            }
        }
        let _ = stdout;
        None
    })
}

pub fn find_ffmpeg() -> &'static str {
    static RESOLVED_FFMPEG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    RESOLVED_FFMPEG
        .get_or_init(|| {
            let bundled_name = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                "binaries/ffmpeg-aarch64-apple-darwin"
            } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
                "binaries/ffmpeg-x86_64-apple-darwin"
            } else if cfg!(target_os = "windows") {
                "binaries/ffmpeg-x86_64-pc-windows-msvc.exe"
            } else {
                "binaries/ffmpeg"
            };

            let sidecar_exe = if cfg!(target_os = "windows") { "ffmpeg.exe" } else { "ffmpeg" };
            let mut candidates: Vec<std::path::PathBuf> = Vec::new();
            if let Ok(exe) = std::env::current_exe() {
                // Production Tauri v2 bundle places externalBin sidecars directly beside the app executable:
                // macOS: Contents/MacOS/ffmpeg | Windows: <install_dir>/ffmpeg.exe
                if let Some(macos_dir) = exe.parent() {
                    candidates.push(macos_dir.join(sidecar_exe));
                    candidates.push(macos_dir.join(bundled_name));
                    if let Some(contents_dir) = macos_dir.parent() {
                        candidates.push(contents_dir.join("Resources").join(sidecar_exe));
                        candidates.push(contents_dir.join("Resources").join(bundled_name));
                    }
                    // Dev build: src-tauri/target/debug/app -> src-tauri/binaries/ffmpeg-*
                    if let Some(src_tauri) = macos_dir.parent().and_then(|p| p.parent()) {
                        candidates.push(src_tauri.join(bundled_name));
                    }
                }
            }
            if let Ok(cwd) = std::env::current_dir() {
                candidates.push(cwd.join(bundled_name));
                candidates.push(cwd.join("src-tauri").join(bundled_name));
            }
            for sys in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"] {
                candidates.push(std::path::PathBuf::from(sys));
            }

            for c in candidates {
                if c.exists()
                    && std::process::Command::new(&c)
                        .arg("-version")
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .is_ok()
                {
                    return c.to_string_lossy().to_string();
                }
            }
            "ffmpeg".to_string()
        })
        .as_str()
}

/// Apply low OS scheduling priority to background FFmpeg processes so foreground apps
/// and live broadcast playback never experience CPU contention.
fn apply_low_priority(cmd: &mut tokio::process::Command) {
    #[cfg(unix)]
    {
        // SAFETY: `libc::setpriority(PRIO_PROCESS, 0, 15)` is a direct kernel syscall on macOS/Linux
        // that takes no pointers and performs no heap allocation between `fork()` and `exec()`.
        unsafe {
            cmd.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 15);
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        // BELOW_NORMAL_PRIORITY_CLASS (0x00004000) | CREATE_NO_WINDOW (0x08000000)
        cmd.creation_flags(0x00004000 | 0x08000000);
    }
}

pub struct FrameMetrics {
    pub blur: f64,
    pub block: f64,
}

fn parse_frame_rate_str(fr_str: &str) -> f64 {
    if let Some((num_s, den_s)) = fr_str.split_once('/') {
        if let (Ok(num), Ok(den)) = (num_s.parse::<f64>(), den_s.parse::<f64>()) {
            if den > 0.0 {
                return (num / den * 1000.0).round() / 1000.0;
            }
        }
    } else if let Ok(v) = fr_str.parse::<f64>() {
        return v;
    }
    24.0
}

fn detect_bit_depth(pix_fmt: &str, profile: &str) -> u32 {
    let pf = pix_fmt.to_lowercase();
    let pr = profile.to_lowercase();
    if pf.contains("12le") || pf.contains("12be") || pf.contains("p12") {
        12
    } else if pf.contains("10le")
        || pf.contains("10be")
        || pf.contains("p10")
        || pr.contains("main 10")
        || pr.contains("high 10")
        || pr.contains("main10")
    {
        10
    } else {
        8
    }
}

fn validate_local_media_input(file_path: &str) -> Result<String, String> {
    let canonical = std::fs::canonicalize(file_path)
        .map_err(|e| format!("Invalid local media path: {}", e))?;
    if !canonical.is_file() {
        return Err("Media path is not a regular file".to_string());
    }
    Ok(canonical.to_string_lossy().to_string())
}

fn validate_non_negative_ts(ts: f64) -> Result<f64, String> {
    if !ts.is_finite() || ts < 0.0 {
        return Err("Invalid timestamp".to_string());
    }
    Ok(ts)
}

pub async fn run_ffprobe_json(file_path: &str) -> Result<Value, String> {
    let safe_path = validate_local_media_input(file_path)?;
    let exe = find_ffprobe();
    let mut cmd = tokio::process::Command::new(exe);
    cmd.kill_on_drop(true);
    cmd.args([
        "-v", "error",
        "-nostdin",
        "-protocol_whitelist", "file",
        "-show_entries", "format=duration,bit_rate,size,format_name,format_long_name,tags",
        "-show_entries", "stream=index,codec_type,codec_name,codec_long_name,pix_fmt,width,height,channels,channel_layout,bit_rate,r_frame_rate,sample_rate,tags,color_space,color_transfer,color_primaries,profile,level,disposition",
        "-of", "json",
        "--",
        &safe_path,
    ]);

    let output = tokio::time::timeout(std::time::Duration::from_secs(12), cmd.output())
        .await
        .map_err(|_| "ffprobe execution timed out after 12 seconds".to_string())?
        .map_err(|e| format!("Failed to execute ffprobe: {}", e))?;

    if !output.status.success() {
        return Err(format!("ffprobe exited with error: {}", String::from_utf8_lossy(&output.stderr)));
    }

    let json_str = String::from_utf8(output.stdout)
        .map_err(|e| format!("Invalid UTF-8 from ffprobe: {}", e))?;

    let parsed = serde_json::from_str(&json_str)
        .map_err(|e| format!("Failed to parse ffprobe JSON: {}", e))?;

    Ok(parsed)
}

/// Low-resource single-frame blur/blockiness probe (1 thread, low OS priority).
pub async fn run_ffmpeg_frame_metrics(file_path: &str, timestamp: f64) -> Result<FrameMetrics, String> {
    let safe_path = validate_local_media_input(file_path)?;
    let safe_ts = validate_non_negative_ts(timestamp)?;
    let exe = find_ffmpeg();
    let mut cmd = tokio::process::Command::new(exe);
    cmd.kill_on_drop(true);
    apply_low_priority(&mut cmd);
    cmd.args([
        "-nostdin",
        "-protocol_whitelist", "file",
        "-threads", "1",
        "-ss", &format!("{:.2}", safe_ts),
        "-i", &safe_path,
        "-vframes", "1",
        "-an",
        "-sn",
        "-vf", "blurdetect,blockdetect,metadata=print:file=-",
        "-f", "null",
        "-",
    ]);

    let output = tokio::time::timeout(std::time::Duration::from_secs(10), cmd.output())
        .await
        .map_err(|_| "ffmpeg frame metrics timed out after 10 seconds".to_string())?
        .map_err(|e| format!("Failed to execute ffmpeg: {}", e))?;

    if !output.status.success() {
        return Err(format!("ffmpeg exited with error: {}", String::from_utf8_lossy(&output.stderr)));
    }

    let stderr_str = String::from_utf8_lossy(&output.stderr);
    let stdout_str = String::from_utf8_lossy(&output.stdout);

    let mut blur = 0.0;
    let mut block = 0.0;

    for line in stdout_str.lines().chain(stderr_str.lines()) {
        if line.contains("lavfi.blur=") {
            if let Some(val_str) = line.split('=').next_back() {
                if let Ok(v) = val_str.trim().parse::<f64>() {
                    blur = v;
                }
            }
        }
        if line.contains("lavfi.block=") {
            if let Some(val_str) = line.split('=').next_back() {
                if let Ok(v) = val_str.trim().parse::<f64>() {
                    block = v;
                }
            }
        }
    }

    Ok(FrameMetrics { blur, block })
}

/// Low-resource EBU R128 loudness probe:
/// - Passes `-vn` (skips video decoding completely — ~90% less CPU)
/// - Seeks to 30% into the file (avoids silent opening logos) and analyzes 6 seconds
/// - Runs single-threaded at low OS priority
pub async fn run_ffmpeg_ebur128(file_path: &str, duration_sec: i32) -> Result<f64, String> {
    let safe_path = validate_local_media_input(file_path)?;
    let exe = find_ffmpeg();
    let mut cmd = tokio::process::Command::new(exe);
    cmd.kill_on_drop(true);
    apply_low_priority(&mut cmd);

    let seek_sec = if duration_sec > 30 {
        (duration_sec as f64) * 0.30
    } else {
        0.0
    };

    cmd.args([
        "-nostdin",
        "-protocol_whitelist", "file",
        "-threads", "1",
        "-ss", &format!("{:.1}", seek_sec),
        "-t", "6",
        "-i", &safe_path,
        "-vn",
        "-sn",
        "-filter_complex", "ebur128=peak=true",
        "-f", "null",
        "-",
    ]);

    let output = tokio::time::timeout(std::time::Duration::from_secs(12), cmd.output())
        .await
        .map_err(|_| "ffmpeg ebur128 timed out after 12 seconds".to_string())?
        .map_err(|e| format!("Failed to execute ffmpeg ebur128: {}", e))?;

    let stderr_str = String::from_utf8_lossy(&output.stderr);
    let mut loudness = -23.0;
    for line in stderr_str.lines() {
        if line.contains("I:") && line.contains("LUFS") {
            if let Some(val_str) = line.rsplit("I:").next() {
                let clean_val = val_str.replace("LUFS", "").trim().to_string();
                if let Ok(v) = clean_val.parse::<f64>() {
                    loudness = v;
                }
            }
        }
    }
    Ok(loudness)
}

/// Structured input for the unified Reference-Benchmarked Quality Scorer (0.0 – 100.0).
/// Benchmark 100.0 = 4K UHD 10-bit+ HDR AV1/HEVC (≥25 Mbps) + Lossless 7.1/Atmos (≥48-96 kHz, broadcast-safe LUFS) in MKV/MP4.
pub struct QualityScoreInput<'a> {
    pub file_path: &'a str,
    pub height: i64,
    pub duration_sec: f64,
    pub video_bitrate_bps: Option<i64>,
    pub frame_rate: Option<f64>,
    pub video_codec: &'a str,
    pub video_profile: &'a str,
    pub bit_depth: u32,
    pub is_hdr: bool,
    pub has_audio: bool,
    pub audio_codec: &'a str,
    pub audio_channels: i32,
    pub audio_sample_rate_hz: u32,
    pub audio_bitrate_bps: i64,
    pub audio_track_count: usize,
    pub subtitle_track_count: usize,
    pub visual_frame_score: Option<f64>, // Phase 2 blur/block score (0–100)
    pub ebur128_loudness: Option<f64>,   // Phase 2 integrated LUFS
}

pub fn get_qualitative_label(score: f32) -> String {
    match score.round() as u32 {
        95..=100 => "Reference Quality".to_string(),
        85..=94 => "Excellent".to_string(),
        75..=84 => "Very Good".to_string(),
        62..=74 => "Good".to_string(),
        48..=61 => "Fair".to_string(),
        30..=47 => "Poor".to_string(),
        _ => "Critically Deficient".to_string(),
    }
}

/// Unified Reference-Benchmarked Quality Scorer (0.0 – 100.0, no artificial center compression).
/// Used by both Pass 1 (fast ffprobe estimate), Pass 2 (deep verification), and Inspector VQS.
pub fn compute_quality_score_unified(input: &QualityScoreInput<'_>) -> VideoQualityScore {
    let mut deductions = Vec::new();
    let mut recommendations = Vec::new();

    let v_codec = input.video_codec.to_lowercase();
    let a_codec = input.audio_codec.to_lowercase();
    let profile = input.video_profile.to_lowercase();
    let ext = input.file_path.rsplit('.').next().unwrap_or("").to_lowercase();

    // Codec efficiency multiplier relative to H.264 (HEVC/AV1 need ~55-65% of H.264 bitrate for equal transparency)
    let is_modern_vcodec = v_codec.contains("av1") || v_codec.contains("hevc") || v_codec.contains("h265") || v_codec.contains("h.265");
    let is_h264 = v_codec.contains("h264") || v_codec.contains("h.264") || v_codec.contains("avc");
    let is_vp9 = v_codec.contains("vp9");
    let is_legacy_vcodec = v_codec.contains("mpeg2") || v_codec.contains("mpeg4") || v_codec.contains("msmpeg") || v_codec.contains("xvid") || v_codec.contains("divx");

    let codec_eff_factor = if is_modern_vcodec {
        0.60
    } else if is_vp9 {
        0.70
    } else if is_h264 {
        1.00
    } else {
        1.35
    };

    // ── 1. VISUAL QUALITY (0 – 100, Weight 30%) ─────────────────────────────────
    // Resolution (0–45)
    let res_pts: f32 = if input.height >= 2160 {
        45.0
    } else if input.height >= 1080 {
        34.0
    } else if input.height >= 720 {
        22.0
    } else if input.height > 0 {
        10.0
    } else {
        0.0
    };

    if input.height > 0 && input.height < 720 {
        deductions.push(QualityIssue {
            category: "Visual".to_string(),
            description: format!("Sub-HD resolution ({}p SD source).", input.height),
            penalty: 24.0,
        });
        recommendations.push(Recommendation {
            action: "Upgrade to HD / 4K".to_string(),
            expected_gain: 18.0,
            description: "Replace SD source with a 1080p or 4K Blu-ray/WEB-DL master.".to_string(),
        });
    }

    // Codec-normalized Bitrate Transparency (0–35)
    // Transparency benchmark (H.264 equivalent Mbps): 4K=40, 1080p=16, 720p=8, SD=4
    let ref_mbps_h264 = if input.height >= 2160 {
        40.0
    } else if input.height >= 1080 {
        16.0
    } else if input.height >= 720 {
        8.0
    } else {
        4.0
    };
    let target_mbps = ref_mbps_h264 * codec_eff_factor;
    let mbps = input.video_bitrate_bps.unwrap_or(0) as f64 / 1_000_000.0;
    let bitrate_ratio = if mbps > 0.0 && target_mbps > 0.0 {
        (mbps / target_mbps).clamp(0.0, 1.0)
    } else {
        0.55 // neutral fallback when container omits bitrate
    };
    let bitrate_pts = (bitrate_ratio as f32) * 35.0;

    if mbps > 0.0 && bitrate_ratio < 0.25 {
        deductions.push(QualityIssue {
            category: "Visual".to_string(),
            description: format!("Low bitrate ({:.1} Mbps) for {}p — compression artifacts likely.", mbps, input.height),
            penalty: 15.0,
        });
    }

    // Color Depth & HDR (0–15)
    let color_pts: f32 = if input.is_hdr && input.bit_depth >= 10 {
        15.0
    } else if input.bit_depth >= 10 || input.is_hdr {
        10.0
    } else {
        5.0
    };

    // Frame Rate (0–5)
    let fps = input.frame_rate.unwrap_or(24.0);
    let fps_pts: f32 = if fps >= 23.9 { 5.0 } else if fps >= 15.0 { 3.0 } else { 1.0 };

    let technical_visual = (res_pts + bitrate_pts + color_pts + fps_pts).clamp(0.0, 100.0);
    // If Phase 2 visual frame sampling ran with a finite score, blend 75% technical + 25% sampled visual quality
    let visual_quality = match input.visual_frame_score {
        Some(v_score) if v_score.is_finite() => {
            ((technical_visual * 0.75) + ((v_score as f32).clamp(0.0, 100.0) * 0.25)).clamp(0.0, 100.0)
        }
        _ => technical_visual,
    };

    // ── 2. AUDIO QUALITY (0 – 100, Weight 25%) ──────────────────────────────────
    let is_lossless_audio = a_codec.contains("truehd")
        || a_codec.contains("dts-hd")
        || a_codec.contains("dtshd")
        || a_codec.contains("flac")
        || a_codec.contains("pcm")
        || a_codec.contains("alac")
        || a_codec.contains("mlp")
        || a_codec.contains("atmos");
    let is_high_audio = a_codec.contains("eac3") || a_codec.contains("dts") || a_codec.contains("opus");
    let is_std_audio = a_codec.contains("aac") || a_codec.contains("ac3");

    let audio_quality: f32 = if !input.has_audio || a_codec == "none" || a_codec.is_empty() {
        deductions.push(QualityIssue {
            category: "Audio".to_string(),
            description: "No audio stream present in media file.".to_string(),
            penalty: 100.0,
        });
        0.0
    } else {
        // Codec tier (0–45)
        let a_codec_pts: f32 = if is_lossless_audio {
            45.0
        } else if is_high_audio {
            34.0
        } else if is_std_audio {
            25.0
        } else {
            12.0
        };

        // Channels (0–30)
        let ch_pts: f32 = if input.audio_channels >= 8 {
            30.0 // 7.1
        } else if input.audio_channels >= 6 {
            24.0 // 5.1
        } else if input.audio_channels >= 2 {
            14.0 // Stereo
        } else {
            6.0  // Mono
        };

        // Sample rate (0–15)
        let sr_pts: f32 = if input.audio_sample_rate_hz >= 96000 {
            15.0
        } else if input.audio_sample_rate_hz >= 48000 {
            12.0
        } else if input.audio_sample_rate_hz >= 44100 {
            9.0
        } else {
            4.0
        };

        // Loudness / Audio Bitrate health (0–10)
        let mut health_pts: f32 = 8.0;
        if let Some(lufs) = input.ebur128_loudness {
            if (-26.0..=-14.0).contains(&lufs) {
                health_pts = 10.0;
            } else if (-32.0..=-10.0).contains(&lufs) {
                health_pts = 7.0;
            } else {
                health_pts = 3.0;
                deductions.push(QualityIssue {
                    category: "Audio".to_string(),
                    description: format!("Non-standard loudness ({:.1} LUFS — broadcast target is -24 to -14 LUFS).", lufs),
                    penalty: 7.0,
                });
            }
        } else if input.audio_bitrate_bps > 0 && input.audio_bitrate_bps < 96_000 && !is_lossless_audio {
            health_pts = 3.0;
            deductions.push(QualityIssue {
                category: "Audio".to_string(),
                description: format!("Low audio bitrate ({} kbps).", input.audio_bitrate_bps / 1000),
                penalty: 5.0,
            });
        }

        (a_codec_pts + ch_pts + sr_pts + health_pts).clamp(0.0, 100.0)
    };

    // ── 3. ENCODING QUALITY (0 – 100, Weight 15%) ───────────────────────────────
    let mut encoding_quality: f32 = if is_modern_vcodec && input.bit_depth >= 10 {
        100.0
    } else if is_modern_vcodec || is_vp9 {
        88.0
    } else if is_h264 && profile.contains("high") {
        82.0
    } else if is_h264 {
        72.0
    } else if is_legacy_vcodec {
        deductions.push(QualityIssue {
            category: "Encoding".to_string(),
            description: format!("Legacy video codec ({}) detected.", input.video_codec.to_uppercase()),
            penalty: 35.0,
        });
        recommendations.push(Recommendation {
            action: "Transcode to HEVC / AV1".to_string(),
            expected_gain: 14.0,
            description: "Re-encode or replace legacy codec with modern 10-bit HEVC or H.264.".to_string(),
        });
        35.0
    } else {
        60.0
    };

    if mbps > 0.0 && bitrate_ratio < 0.25 {
        encoding_quality = (encoding_quality - 15.0).max(10.0);
    }

    // ── 4. CONTAINER QUALITY (0 – 100, Weight 10%) ──────────────────────────────
    let mut container_quality: f32 = match ext.as_str() {
        "mkv" | "mp4" | "m4v" => 90.0,
        "mov" | "webm" => 80.0,
        "avi" | "wmv" | "flv" => {
            deductions.push(QualityIssue {
                category: "Container".to_string(),
                description: format!("Legacy container format (.{}).", ext),
                penalty: 25.0,
            });
            recommendations.push(Recommendation {
                action: "Remux to MKV / MP4".to_string(),
                expected_gain: 8.0,
                description: "Losslessly remux into a modern MKV or MP4 container.".to_string(),
            });
            40.0
        }
        _ => 70.0,
    };
    if input.subtitle_track_count > 0 {
        container_quality += 5.0;
    }
    if input.audio_track_count > 1 {
        container_quality += 5.0;
    }
    container_quality = container_quality.clamp(0.0, 100.0);

    // ── 5. COMPATIBILITY (0 – 100, Weight 10%) ──────────────────────────────────
    let compatibility: f32 = if (ext == "mp4" || ext == "m4v" || ext == "mov") && is_h264 && (is_std_audio || !input.has_audio) {
        100.0 // Direct hardware playout without transcode
    } else if ext == "mp4" || ext == "mkv" || ext == "mov" {
        if is_modern_vcodec { 82.0 } else { 88.0 }
    } else if ext == "avi" || ext == "wmv" || ext == "flv" {
        45.0
    } else {
        70.0
    };

    // ── 6. INTEGRITY (0 – 100, Weight 5%) ───────────────────────────────────────
    let mut integrity: f32 = 10.0;
    if input.duration_sec > 0.0 { integrity += 40.0; }
    if input.height > 0 { integrity += 30.0; }
    if input.has_audio { integrity += 20.0; }
    integrity = integrity.clamp(0.0, 100.0);

    // ── 7. ARCHIVAL QUALITY (0 – 100, Weight 5%) ────────────────────────────────
    let mut archival_quality: f32 = 10.0;
    if is_lossless_audio { archival_quality += 35.0; } else if is_high_audio { archival_quality += 20.0; } else if is_std_audio { archival_quality += 10.0; }
    if input.is_hdr && input.bit_depth >= 10 { archival_quality += 30.0; } else if input.bit_depth >= 10 { archival_quality += 20.0; } else if input.height >= 1080 { archival_quality += 10.0; }
    if ext == "mkv" || ext == "mp4" { archival_quality += 15.0; }
    if input.subtitle_track_count > 0 || input.audio_track_count > 1 { archival_quality += 10.0; }
    archival_quality = archival_quality.clamp(0.0, 100.0);

    // ── WEIGHTED OVERALL SCORE (0.0 – 100.0) ────────────────────────────────────
    let overall_raw = (visual_quality * 0.30)
        + (audio_quality * 0.25)
        + (encoding_quality * 0.15)
        + (container_quality * 0.10)
        + (compatibility * 0.10)
        + (integrity * 0.05)
        + (archival_quality * 0.05);

    let round1 = |v: f32| {
        if !v.is_finite() {
            0.0
        } else {
            (v.clamp(0.0, 100.0) * 10.0).round() / 10.0
        }
    };
    let overall = round1(overall_raw);
    let confidence = if input.visual_frame_score.is_some() && input.ebur128_loudness.is_some() {
        96.0
    } else {
        78.0
    };

    VideoQualityScore {
        overall,
        visual_quality: round1(visual_quality),
        audio_quality: round1(audio_quality),
        encoding_quality: round1(encoding_quality),
        container_quality: round1(container_quality),
        integrity: round1(integrity),
        compatibility: round1(compatibility),
        archival_quality: round1(archival_quality),
        confidence,
        qualitative_rating: get_qualitative_label(overall),
        deductions,
        recommendations,
    }
}

pub async fn compute_video_quality_score(
    file_path: &str,
    visual_frame_score: Option<f64>,
    ebur128_loudness: Option<f64>,
) -> Result<VideoQualityScore, String> {
    let info = probe_universal_media(file_path).await?;
    let v = info.video_streams.first();
    let a = info.audio_streams.first();

    let input = QualityScoreInput {
        file_path,
        height: v.map(|s| s.height as i64).unwrap_or(0),
        duration_sec: info.container.duration_sec,
        video_bitrate_bps: if info.container.bitrate > 0 { Some(info.container.bitrate) } else { None },
        frame_rate: v.map(|s| s.frame_rate),
        video_codec: v.map(|s| s.codec_name.as_str()).unwrap_or("unknown"),
        video_profile: v.map(|s| s.profile.as_str()).unwrap_or("unknown"),
        bit_depth: v.map(|s| s.bit_depth).unwrap_or(8),
        is_hdr: v.map(|s| s.is_hdr).unwrap_or(false),
        has_audio: a.is_some(),
        audio_codec: a.map(|s| s.codec_name.as_str()).unwrap_or("none"),
        audio_channels: a.map(|s| s.channels as i32).unwrap_or(0),
        audio_sample_rate_hz: a.map(|s| s.sample_rate).unwrap_or(48000),
        audio_bitrate_bps: a.map(|s| s.bitrate).unwrap_or(0),
        audio_track_count: info.audio_streams.len(),
        subtitle_track_count: info.subtitle_streams.len(),
        visual_frame_score,
        ebur128_loudness,
    };

    Ok(compute_quality_score_unified(&input))
}

pub struct MediaReader {
    pub file_path: String,
    pub info: UniversalMediaInfo,
}

impl MediaReader {
    pub async fn open(file_path: &str) -> Result<Self, String> {
        let info = probe_universal_media(file_path).await?;
        Ok(Self {
            file_path: file_path.to_string(),
            info,
        })
    }

    pub fn info(&self) -> &UniversalMediaInfo {
        &self.info
    }

    pub fn video_streams(&self) -> &[VideoStreamInfo] {
        &self.info.video_streams
    }

    pub fn audio_streams(&self) -> &[AudioStreamInfo] {
        &self.info.audio_streams
    }

    pub fn subtitle_streams(&self) -> &[SubtitleStreamInfo] {
        &self.info.subtitle_streams
    }
}

pub async fn extract_thumbnail_frame(file_path: &str, timestamp_sec: f64) -> Result<String, String> {
    let safe_path = validate_local_media_input(file_path)?;
    let safe_ts = validate_non_negative_ts(timestamp_sec)?;
    let exe = find_ffmpeg();
    let out_dir = std::env::temp_dir().join("szklana_thumbnails");
    let _ = std::fs::create_dir_all(&out_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&out_dir, std::fs::Permissions::from_mode(0o700));
    }
    let out_file = out_dir.join(format!("thumb_{}.jpg", uuid::Uuid::new_v4()));

    let mut cmd = tokio::process::Command::new(exe);
    cmd.kill_on_drop(true);
    apply_low_priority(&mut cmd);
    cmd.args([
        "-nostdin",
        "-protocol_whitelist", "file",
        "-threads", "1",
        "-ss", &format!("{:.2}", safe_ts),
        "-i", &safe_path,
        "-vframes", "1",
        "-q:v", "2",
        "-y",
        out_file.to_str().unwrap_or(""),
    ]);

    let output = tokio::time::timeout(std::time::Duration::from_secs(8), cmd.output())
        .await
        .map_err(|_| "Thumbnail extraction timed out after 8 seconds".to_string())?
        .map_err(|e| format!("Thumbnail generation failed: {}", e))?;

    if !output.status.success() || !out_file.exists() {
        return Err("Failed to extract frame thumbnail via FFmpeg".to_string());
    }

    Ok(out_file.to_string_lossy().to_string())
}

/// Lightweight stream prober using bundled `ffmpeg -i` stderr when `ffprobe` is not
/// installed on the system. Reliably discovers video, audio, and embedded MKV/MP4 subtitle streams.
async fn probe_universal_via_ffmpeg(file_path: &str) -> Result<UniversalMediaInfo, String> {
    let safe_path = validate_local_media_input(file_path)?;
    let exe = find_ffmpeg();
    let mut cmd = tokio::process::Command::new(exe);
    cmd.kill_on_drop(true);
    cmd.args(["-hide_banner", "-nostdin", "-protocol_whitelist", "file", "-i", &safe_path]);

    let output = tokio::time::timeout(std::time::Duration::from_secs(10), cmd.output())
        .await
        .map_err(|_| "ffmpeg probe timed out".to_string())?
        .map_err(|e| format!("Failed to execute bundled ffmpeg ({}): {}", exe, e))?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut duration_sec = 0.0_f64;
    let mut bitrate = 0_i64;
    let mut video_streams: Vec<VideoStreamInfo> = Vec::new();
    let mut audio_streams: Vec<AudioStreamInfo> = Vec::new();
    let mut subtitle_streams: Vec<SubtitleStreamInfo> = Vec::new();
    let mut sub_idx: usize = 0;

    static DUR_RE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    static BR_RE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    static STREAM_RE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    static DIM_RE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    static HZ_RE: OnceLock<Option<regex::Regex>> = OnceLock::new();

    let dur_re = DUR_RE.get_or_init(|| regex::Regex::new(r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)").ok());
    let br_re = BR_RE.get_or_init(|| regex::Regex::new(r"bitrate:\s*(\d+)\s*kb/s").ok());
    let stream_re = STREAM_RE.get_or_init(|| {
        regex::Regex::new(
            r"Stream #0:(\d+)(?:\(([^)]+)\))?(?:\[[^\]]+\])?:\s*(Video|Audio|Subtitle):\s*([a-zA-Z0-9_]+)(.*)"
        ).ok()
    });
    let dim_re = DIM_RE.get_or_init(|| regex::Regex::new(r"\b(\d{3,4})x(\d{3,4})\b").ok());
    let hz_re = HZ_RE.get_or_init(|| regex::Regex::new(r"(\d+)\s*Hz").ok());

    let mut last_stream_kind: Option<&str> = None;

    for line in stderr.lines() {
        let trimmed = line.trim();
        // Capture per-stream `title : ...` metadata lines immediately following a Stream #0:N line
        if let Some(rest_title) = trimmed.strip_prefix("title") {
            if let Some(colon_pos) = rest_title.find(':') {
                let title_val = rest_title[colon_pos + 1..].trim();
                if !title_val.is_empty() {
                    match last_stream_kind {
                        Some("Audio") => {
                            if let Some(last) = audio_streams.last_mut() {
                                if last.title.is_none() {
                                    last.title = Some(title_val.to_string());
                                }
                            }
                        }
                        Some("Subtitle") => {
                            if let Some(last) = subtitle_streams.last_mut() {
                                if last.title.is_none() {
                                    last.title = Some(title_val.to_string());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(ref re) = dur_re {
            if let Some(cap) = re.captures(trimmed) {
                let h: f64 = cap[1].parse().unwrap_or(0.0);
                let m: f64 = cap[2].parse().unwrap_or(0.0);
                let s: f64 = cap[3].parse().unwrap_or(0.0);
                duration_sec = h * 3600.0 + m * 60.0 + s;
            }
        }
        if let Some(ref re) = br_re {
            if let Some(cap) = re.captures(trimmed) {
                bitrate = cap[1].parse::<i64>().unwrap_or(0) * 1000;
            }
        }
        if let Some(ref re) = stream_re {
            if let Some(cap) = re.captures(trimmed) {
                let abs_idx: usize = cap[1].parse().unwrap_or(0);
                let lang = cap.get(2).map(|m| m.as_str().to_lowercase()).unwrap_or_else(|| "und".to_string());
                let kind = &cap[3];
                let codec = cap[4].to_lowercase();
                let rest = cap.get(5).map(|m| m.as_str()).unwrap_or("");
                let is_default = rest.contains("(default)");
                let is_forced = rest.contains("(forced)");

                match kind {
                    "Video" => {
                        last_stream_kind = Some("Video");
                        let (w, h) = dim_re
                            .as_ref()
                            .and_then(|r| r.captures(rest))
                            .map(|c| (c[1].parse().unwrap_or(1920), c[2].parse().unwrap_or(1080)))
                            .unwrap_or((1920, 1080));
                        video_streams.push(VideoStreamInfo {
                            index: abs_idx,
                            codec_name: codec.clone(),
                            codec_long_name: codec,
                            profile: "unknown".to_string(),
                            level: 0,
                            width: w,
                            height: h,
                            bit_depth: if rest.contains("10le") { 10 } else { 8 },
                            frame_rate: 23.976,
                            color_space: "unknown".to_string(),
                            color_transfer: "unknown".to_string(),
                            color_primaries: "unknown".to_string(),
                            is_hdr: false,
                        });
                    }
                    "Audio" => {
                        last_stream_kind = Some("Audio");
                        let sr = hz_re
                            .as_ref()
                            .and_then(|r| r.captures(rest))
                            .and_then(|c| c[1].parse().ok())
                            .unwrap_or(48000);
                        let (channels, layout) = if rest.contains("7.1") {
                            (8, "7.1".to_string())
                        } else if rest.contains("5.1") {
                            (6, "5.1".to_string())
                        } else if rest.contains("mono") {
                            (1, "mono".to_string())
                        } else {
                            (2, "stereo".to_string())
                        };
                        audio_streams.push(AudioStreamInfo {
                            index: abs_idx,
                            codec_name: codec.clone(),
                            codec_long_name: codec,
                            sample_rate: sr,
                            channels,
                            channel_layout: layout,
                            language: lang,
                            bitrate: 0,
                            title: None,
                            is_default,
                        });
                    }
                    "Subtitle" => {
                        last_stream_kind = Some("Subtitle");
                        subtitle_streams.push(SubtitleStreamInfo {
                            index: abs_idx,
                            subtitle_stream_index: sub_idx,
                            codec_name: codec,
                            language: lang,
                            title: None,
                            is_default,
                            is_forced,
                        });
                        sub_idx += 1;
                    }
                    _ => {
                        last_stream_kind = None;
                    }
                }
            }
        }
    }

    let size_bytes = std::fs::metadata(file_path).map(|m| m.len() as i64).unwrap_or(0);
    let ext = std::path::Path::new(file_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("unknown")
        .to_lowercase();

    Ok(UniversalMediaInfo {
        file_path: file_path.to_string(),
        is_valid: !video_streams.is_empty() || !audio_streams.is_empty(),
        container: ContainerInfo {
            format_name: ext.clone(),
            format_long_name: ext,
            duration_sec,
            size_bytes,
            bitrate,
            start_time: 0.0,
        },
        video_streams,
        audio_streams,
        subtitle_streams,
        metadata: MediaFileMetadata {
            title: None,
            encoder: None,
            creation_time: None,
            writing_library: None,
            custom_tags: std::collections::HashMap::new(),
        },
    })
}

pub async fn probe_universal_media(file_path: &str) -> Result<UniversalMediaInfo, String> {
    let raw_meta = match run_ffprobe_json(file_path).await {
        Ok(v) => v,
        Err(_) => return probe_universal_via_ffmpeg(file_path).await,
    };

    let format_obj = raw_meta.get("format");
    let streams_arr = raw_meta.get("streams").and_then(|s| s.as_array());

    let format_name = format_obj
        .and_then(|f| f.get("format_name"))
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let format_long_name = format_obj
        .and_then(|f| f.get("format_long_name"))
        .and_then(|v| v.as_str())
        .unwrap_or(&format_name)
        .to_string();
    let duration_sec = format_obj
        .and_then(|f| f.get("duration"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let size_bytes = format_obj
        .and_then(|f| f.get("size"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let bitrate = format_obj
        .and_then(|f| f.get("bit_rate"))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let container = ContainerInfo {
        format_name,
        format_long_name,
        duration_sec,
        size_bytes,
        bitrate,
        start_time: 0.0,
    };

    let mut video_streams: Vec<VideoStreamInfo> = Vec::new();
    let mut audio_streams: Vec<AudioStreamInfo> = Vec::new();
    let mut subtitle_streams: Vec<SubtitleStreamInfo> = Vec::new();
    let mut subtitle_counter: usize = 0;

    if let Some(arr) = streams_arr {
        for (idx, stream) in arr.iter().enumerate() {
            let codec_type = stream.get("codec_type").and_then(|c| c.as_str()).unwrap_or("");
            let codec_name = stream.get("codec_name").and_then(|c| c.as_str()).unwrap_or("unknown").to_string();
            let codec_long_name = stream.get("codec_long_name").and_then(|c| c.as_str()).unwrap_or(&codec_name).to_string();
            let stream_index = stream.get("index").and_then(|i| i.as_u64()).unwrap_or(idx as u64) as usize;
            let disposition = stream.get("disposition");
            let is_stream_default = disposition.and_then(|d| d.get("default")).and_then(|v| v.as_i64()).unwrap_or(0) == 1;
            let is_stream_forced = disposition.and_then(|d| d.get("forced")).and_then(|v| v.as_i64()).unwrap_or(0) == 1;
            let stream_title = stream.get("tags").and_then(|t| t.get("title")).and_then(|v| v.as_str()).map(|s| s.to_string());

            match codec_type {
                "video" => {
                    let width = stream.get("width").and_then(|w| w.as_u64()).unwrap_or(0) as u32;
                    let height = stream.get("height").and_then(|h| h.as_u64()).unwrap_or(0) as u32;
                    let profile = stream.get("profile").and_then(|p| p.as_str()).unwrap_or("Main").to_string();
                    let pix_fmt = stream.get("pix_fmt").and_then(|p| p.as_str()).unwrap_or("");
                    let level = stream.get("level").and_then(|l| l.as_i64()).unwrap_or(0);
                    let color_space = stream.get("color_space").and_then(|c| c.as_str()).unwrap_or("bt709").to_string();
                    let color_transfer = stream.get("color_transfer").and_then(|c| c.as_str()).unwrap_or("bt709").to_string();
                    let color_primaries = stream.get("color_primaries").and_then(|c| c.as_str()).unwrap_or("bt709").to_string();
                    let is_hdr = color_transfer.contains("smpte2084")
                        || color_transfer.contains("arib-std-b67")
                        || color_primaries.contains("bt2020")
                        || color_space.contains("bt2020");
                    let bit_depth = detect_bit_depth(pix_fmt, &profile);
                    let frame_rate = stream
                        .get("r_frame_rate")
                        .and_then(|f| f.as_str())
                        .map(parse_frame_rate_str)
                        .unwrap_or(24.0);

                    video_streams.push(VideoStreamInfo {
                        index: stream_index,
                        codec_name,
                        codec_long_name,
                        profile,
                        level,
                        width,
                        height,
                        bit_depth,
                        frame_rate,
                        color_space,
                        color_transfer,
                        color_primaries,
                        is_hdr,
                    });
                }
                "audio" => {
                    let sample_rate = stream.get("sample_rate").and_then(|s| s.as_str()).and_then(|s| s.parse::<u32>().ok()).unwrap_or(48000);
                    let channels = stream.get("channels").and_then(|c| c.as_u64()).unwrap_or(2) as u32;
                    let lang = stream.get("tags").and_then(|t| t.get("language")).and_then(|l| l.as_str()).unwrap_or("und").to_string();
                    let channel_layout = stream.get("channel_layout").and_then(|c| c.as_str()).unwrap_or("").to_string();
                    let real_layout = if !channel_layout.is_empty() {
                        channel_layout
                    } else if channels >= 8 {
                        "7.1".to_string()
                    } else if channels >= 6 {
                        "5.1".to_string()
                    } else if channels == 1 {
                        "Mono".to_string()
                    } else {
                        "Stereo".to_string()
                    };
                    let stream_bitrate = stream.get("bit_rate").and_then(|b| b.as_str()).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);

                    audio_streams.push(AudioStreamInfo {
                        index: stream_index,
                        codec_name,
                        codec_long_name,
                        sample_rate,
                        channels,
                        channel_layout: real_layout,
                        language: lang,
                        bitrate: stream_bitrate,
                        title: stream_title,
                        is_default: is_stream_default,
                    });
                }
                "subtitle" => {
                    let lang = stream.get("tags").and_then(|t| t.get("language")).and_then(|l| l.as_str()).unwrap_or("und").to_string();
                    subtitle_streams.push(SubtitleStreamInfo {
                        index: stream_index,
                        subtitle_stream_index: subtitle_counter,
                        codec_name,
                        language: lang,
                        title: stream_title,
                        is_default: is_stream_default,
                        is_forced: is_stream_forced,
                    });
                    subtitle_counter += 1;
                }
                _ => {}
            }
        }
    }

    let title = format_obj.and_then(|f| f.get("tags")).and_then(|t| t.get("title")).and_then(|v| v.as_str()).map(|s| s.to_string());
    let encoder = format_obj.and_then(|f| f.get("tags")).and_then(|t| t.get("encoder")).and_then(|v| v.as_str()).map(|s| s.to_string());

    let metadata = MediaFileMetadata {
        title,
        encoder,
        creation_time: None,
        writing_library: None,
        custom_tags: std::collections::HashMap::new(),
    };

    Ok(UniversalMediaInfo {
        file_path: file_path.to_string(),
        container,
        video_streams,
        audio_streams,
        subtitle_streams,
        metadata,
        is_valid: true,
    })
}

#[cfg(test)]
mod vqs_tests {
    use super::*;

    #[test]
    fn reference_4k_hdr_lossless_scores_reference_quality() {
        let input = QualityScoreInput {
            file_path: "/movies/Dune.2021.2160p.Remux.mkv",
            height: 2160,
            duration_sec: 9300.0,
            video_bitrate_bps: Some(55_000_000),
            frame_rate: Some(23.976),
            video_codec: "hevc",
            video_profile: "Main 10",
            bit_depth: 10,
            is_hdr: true,
            has_audio: true,
            audio_codec: "truehd",
            audio_channels: 8,
            audio_sample_rate_hz: 96000,
            audio_bitrate_bps: 4_500_000,
            audio_track_count: 3,
            subtitle_track_count: 5,
            visual_frame_score: Some(98.0),
            ebur128_loudness: Some(-20.0),
        };
        let score = compute_quality_score_unified(&input);
        assert!(score.overall >= 95.0, "Expected Reference Quality >= 95, got {}", score.overall);
        assert_eq!(score.qualitative_rating, "Reference Quality");
    }

    #[test]
    fn sd_legacy_avi_with_missing_audio_scores_poor_or_deficient() {
        let input = QualityScoreInput {
            file_path: "/movies/old_rip.avi",
            height: 480,
            duration_sec: 5400.0,
            video_bitrate_bps: Some(700_000),
            frame_rate: Some(25.0),
            video_codec: "xvid",
            video_profile: "Simple",
            bit_depth: 8,
            is_hdr: false,
            has_audio: false,
            audio_codec: "none",
            audio_channels: 0,
            audio_sample_rate_hz: 0,
            audio_bitrate_bps: 0,
            audio_track_count: 0,
            subtitle_track_count: 0,
            visual_frame_score: None,
            ebur128_loudness: None,
        };
        let score = compute_quality_score_unified(&input);
        assert!(score.overall < 45.0, "Expected low score, got {}", score.overall);
        assert!(!score.deductions.is_empty());
    }

    #[test]
    fn frame_rate_and_bit_depth_helpers_parse_correctly() {
        assert!((parse_frame_rate_str("24000/1001") - 23.976).abs() < 0.01);
        assert_eq!(parse_frame_rate_str("60/1"), 60.0);
        assert_eq!(detect_bit_depth("yuv420p10le", "Main 10"), 10);
        assert_eq!(detect_bit_depth("yuv420p12le", "Main 12"), 12);
        assert_eq!(detect_bit_depth("yuv420p", "High"), 8);
    }
}
