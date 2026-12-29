//! Size-capped rotating file logger (`<AppData>/logs/szklana.log` + `.1` backup),
//! Rust panic hook, and frontend error bridge so production bugs are always traceable.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::commands::require_main_window;
use tauri::Manager;

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024; // 5 MB active + 5 MB rotated backup = <= 10 MB total
const LOG_FILENAME: &str = "szklana.log";
const LOG_BACKUP_FILENAME: &str = "szklana.log.1";

static LOG_DIR_STATE: OnceLock<PathBuf> = OnceLock::new();

#[derive(Clone)]
struct RotatingFileState {
    path: PathBuf,
    backup_path: PathBuf,
    file: Arc<Mutex<Option<File>>>,
    max_bytes: u64,
}

impl RotatingFileState {
    fn new(log_dir: &Path, max_bytes: u64) -> Self {
        let _ = fs::create_dir_all(log_dir);
        let path = log_dir.join(LOG_FILENAME);
        let backup_path = log_dir.join(LOG_BACKUP_FILENAME);
        let opened = OpenOptions::new().create(true).append(true).open(&path).ok();
        Self {
            path,
            backup_path,
            file: Arc::new(Mutex::new(opened)),
            max_bytes,
        }
    }

    fn write_bytes(&self, buf: &[u8]) {
        if let Ok(mut guard) = self.file.lock() {
            // Check size and rotate if >= max_bytes
            if let Ok(meta) = fs::metadata(&self.path) {
                if meta.len() >= self.max_bytes {
                    *guard = None;
                    let _ = fs::remove_file(&self.backup_path);
                    let _ = fs::rename(&self.path, &self.backup_path);
                    *guard = OpenOptions::new().create(true).append(true).open(&self.path).ok();
                }
            }
            if guard.is_none() {
                *guard = OpenOptions::new().create(true).append(true).open(&self.path).ok();
            }
            if let Some(ref mut f) = *guard {
                let _ = f.write_all(buf);
                let _ = f.flush();
            }
        }
    }
}

struct DualWriter {
    file_state: RotatingFileState,
}

impl Write for DualWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = io::stderr().write_all(buf);
        self.file_state.write_bytes(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = io::stderr().flush();
        Ok(())
    }
}

#[derive(Clone)]
struct DualMakeWriter {
    file_state: RotatingFileState,
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for DualMakeWriter {
    type Writer = DualWriter;

    fn make_writer(&'a self) -> Self::Writer {
        DualWriter {
            file_state: self.file_state.clone(),
        }
    }
}

/// Initializes structured `tracing` writing to both stderr and `<log_dir>/szklana.log` (5 MB rotating),
/// plus a panic hook that persists Rust panics before aborting/unwinding.
pub fn init_logging(log_dir: PathBuf) {
    let _ = LOG_DIR_STATE.set(log_dir.clone());
    let file_state = RotatingFileState::new(&log_dir, MAX_LOG_BYTES);
    let panic_state = file_state.clone();

    let make_writer = DualMakeWriter { file_state };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        .with_writer(make_writer)
        .try_init();

    // Persist Rust panics straight into szklana.log before running the previous panic hook
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ts = chrono::Utc::now().to_rfc3339();
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(|s| s.as_str()))
            .unwrap_or("non-string panic payload");
        let line = format!("{} ERROR [PANIC] {} at {}\n", ts, payload, loc);
        panic_state.write_bytes(line.as_bytes());
        prev_hook(info);
    }));

    tracing::info!(
        "Szklana Skryznka v{} logging initialized (dir={})",
        env!("CARGO_PKG_VERSION"),
        log_dir.display()
    );
}

/// Records uncaught frontend errors (`ErrorBoundary`, `window.onerror`, `unhandledrejection`) into `szklana.log`.
#[tauri::command]
pub async fn log_frontend_error(
    level: String,
    source: String,
    message: String,
    stack: Option<String>,
) -> Result<(), String> {
    let clean_msg: String = message.chars().take(1500).collect();
    let clean_src: String = source.chars().take(80).collect();
    let clean_stack: String = stack
        .unwrap_or_default()
        .chars()
        .take(2000)
        .collect();

    if level.eq_ignore_ascii_case("warn") {
        if clean_stack.is_empty() {
            tracing::warn!("[FRONTEND:{}] {}", clean_src, clean_msg);
        } else {
            tracing::warn!("[FRONTEND:{}] {} | stack: {}", clean_src, clean_msg, clean_stack);
        }
    } else if clean_stack.is_empty() {
        tracing::error!("[FRONTEND:{}] {}", clean_src, clean_msg);
    } else {
        tracing::error!("[FRONTEND:{}] {} | stack: {}", clean_src, clean_msg, clean_stack);
    }
    Ok(())
}

/// Returns the last `lines` (default 150, max 500) of `<AppData>/logs/szklana.log` for one-click bug reporting.
#[tauri::command]
pub async fn get_recent_logs(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    lines: Option<usize>,
) -> Result<String, String> {
    require_main_window(&window)?;
    let log_dir = LOG_DIR_STATE
        .get()
        .cloned()
        .or_else(|| app.path().app_data_dir().ok().map(|d| d.join("logs")))
        .ok_or_else(|| "Unable to resolve logs directory".to_string())?;
    let log_path = log_dir.join(LOG_FILENAME);
    let max_lines = lines.unwrap_or(150).clamp(10, 500);

    tokio::task::spawn_blocking(move || {
        if !log_path.exists() {
            return Ok("(No logs recorded yet)".to_string());
        }
        let content = fs::read_to_string(&log_path)
            .map_err(|e| format!("Failed to read log file: {}", e))?;
        let all_lines: Vec<&str> = content.lines().collect();
        let start = all_lines.len().saturating_sub(max_lines);
        Ok(all_lines[start..].join("\n"))
    })
    .await
    .map_err(|e| format!("Log read task failed: {}", e))?
}

/// Opens `<AppData>/logs` in the native OS file manager (Finder / Explorer).
#[tauri::command]
pub async fn open_logs_folder(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
) -> Result<(), String> {
    require_main_window(&window)?;
    let log_dir = LOG_DIR_STATE
        .get()
        .cloned()
        .or_else(|| app.path().app_data_dir().ok().map(|d| d.join("logs")))
        .ok_or_else(|| "Unable to resolve logs directory".to_string())?;
    let _ = fs::create_dir_all(&log_dir);
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(log_dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("Failed to open logs folder: {}", e))
}

#[cfg(test)]
mod logging_tests {
    use super::*;

    #[test]
    fn rotating_log_writer_rotates_when_exceeding_max_bytes() {
        let dir = std::env::temp_dir().join(format!("szklana_log_test_{}", uuid::Uuid::new_v4()));
        let state = RotatingFileState::new(&dir, 64);

        state.write_bytes(b"first line that is long enough to exceed sixty-four bytes easily!!\n");
        state.write_bytes(b"second line triggers rotation\n");

        let current = fs::read_to_string(dir.join(LOG_FILENAME)).unwrap();
        let backup = fs::read_to_string(dir.join(LOG_BACKUP_FILENAME)).unwrap();
        assert!(current.contains("second line triggers rotation"));
        assert!(backup.contains("first line"));

        let _ = fs::remove_dir_all(&dir);
    }
}
