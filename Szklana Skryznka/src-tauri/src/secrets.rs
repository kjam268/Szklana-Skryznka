use sqlx::SqlitePool;
use tracing::{info, warn};

const KEYCHAIN_SERVICE: &str = "com.george.szklana-skryznka";

/// Returns true for setting keys that contain sensitive third-party API credentials.
pub fn is_secret_key(key: &str) -> bool {
    key.ends_with("_api_key")
}

/// Store a secret in the OS credential vault (macOS Keychain / Windows Credential Manager)
/// and remove any legacy plaintext copy from SQLite `settings`.
/// Falls back to SQLite only if the OS keychain is unavailable (e.g. headless CI/test).
pub async fn set_secret(pool: &SqlitePool, key: &str, value: &str) -> Result<(), String> {
    let trimmed = value.trim();
    match keyring::Entry::new(KEYCHAIN_SERVICE, key) {
        Ok(entry) => {
            if trimmed.is_empty() {
                let _ = entry.delete_credential();
            } else if let Err(e) = entry.set_password(trimmed) {
                warn!("OS Keychain write failed for '{}' ({}); falling back to SQLite.", key, e);
                sqlx::query("INSERT INTO settings (key, value) VALUES ($1, $2) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
                    .bind(key)
                    .bind(trimmed)
                    .execute(pool)
                    .await
                    .map_err(|err| err.to_string())?;
                return Ok(());
            }
            // Purge legacy plaintext SQLite copy on successful keychain write/delete
            let _ = sqlx::query("DELETE FROM settings WHERE key = $1")
                .bind(key)
                .execute(pool)
                .await;
            Ok(())
        }
        Err(e) => {
            warn!("OS Keychain unavailable for '{}' ({}); falling back to SQLite.", key, e);
            sqlx::query("INSERT INTO settings (key, value) VALUES ($1, $2) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
                .bind(key)
                .bind(trimmed)
                .execute(pool)
                .await
                .map_err(|err| err.to_string())?;
            Ok(())
        }
    }
}

/// Load a secret using dual-read migration:
/// 1. Check OS Keychain first.
/// 2. If absent, check legacy SQLite `settings`; if found, transparently migrate to OS Keychain
///    and delete the plaintext SQLite row.
pub async fn get_secret(pool: &SqlitePool, key: &str) -> Option<String> {
    if let Ok(entry) = keyring::Entry::new(KEYCHAIN_SERVICE, key) {
        if let Ok(pw) = entry.get_password() {
            if !pw.trim().is_empty() {
                return Some(pw);
            }
        }
    }

    // Legacy SQLite fallback + transparent migration
    let legacy: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .unwrap_or(None);

    if let Some(ref val) = legacy {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            if let Ok(entry) = keyring::Entry::new(KEYCHAIN_SERVICE, key) {
                if entry.set_password(trimmed).is_ok() {
                    info!("Migrated secret '{}' from SQLite to OS Keychain.", key);
                    let _ = sqlx::query("DELETE FROM settings WHERE key = $1")
                        .bind(key)
                        .execute(pool)
                        .await;
                }
            }
            return Some(trimmed.to_string());
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_secret_keys_accurately() {
        assert!(is_secret_key("tmdb_api_key"));
        assert!(is_secret_key("omdb_api_key"));
        assert!(is_secret_key("anilist_api_key"));
        assert!(is_secret_key("opensubtitles_api_key"));
        assert!(!is_secret_key("hls_quality"));
        assert!(!is_secret_key("default_subtitle_lang"));
        assert!(!is_secret_key("scanned_paths"));
    }
}
