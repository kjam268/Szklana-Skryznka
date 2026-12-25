use sqlx::SqlitePool;

/// Returns true for setting keys that contain sensitive third-party API credentials.
pub fn is_secret_key(key: &str) -> bool {
    key.ends_with("_api_key")
}

/// Store a secret in the local SQLite `settings` table (avoids OS Keychain prompts
/// on unsigned/ad-hoc-signed local builds). Deleting/clearing an empty value removes the row.
pub async fn set_secret(pool: &SqlitePool, key: &str, value: &str) -> Result<(), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        sqlx::query("DELETE FROM settings WHERE key = $1")
            .bind(key)
            .execute(pool)
            .await
            .map_err(|err| err.to_string())?;
    } else {
        sqlx::query("INSERT INTO settings (key, value) VALUES ($1, $2) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
            .bind(key)
            .bind(trimmed)
            .execute(pool)
            .await
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

/// Load a secret from the local SQLite `settings` table.
pub async fn get_secret(pool: &SqlitePool, key: &str) -> Option<String> {
    let val: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .unwrap_or(None);

    val.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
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
