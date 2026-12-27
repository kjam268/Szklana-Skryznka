use tauri::Manager;
use crate::commands::require_main_window;

static ACTIVE_THEME_ICON_BYTES: std::sync::OnceLock<std::sync::Mutex<Option<Vec<u8>>>> =
    std::sync::OnceLock::new();

pub(crate) fn active_theme_icon_bytes() -> &'static std::sync::Mutex<Option<Vec<u8>>> {
    ACTIVE_THEME_ICON_BYTES.get_or_init(|| std::sync::Mutex::new(None))
}

/// Dynamically updates the native OS application icons — system tray, window/Alt-Tab
/// switcher (Windows/Linux), and Dock/Cmd+Tab switcher (macOS) — to a celebration's
/// themed logo PNG, or restores the original default icon when `png_bytes` is `None`.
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
