use sqlx::{SqlitePool, Row};
use chrono::{DateTime, Utc};
use crate::models::{PlayoutState, ScheduleEntryDetails, ScheduleEntry};

async fn fetch_entry_details(
    pool: &SqlitePool,
    entry: ScheduleEntry,
) -> Result<Option<ScheduleEntryDetails>, sqlx::Error> {
    let row_opt = sqlx::query(
        "SELECT mi.title, mi.media_type, mi.runtime, mi.poster_path, mi.backdrop_path, \
         mi.synopsis, mi.year, \
         mf.file_path, mf.audio_tracks, mf.audio_language, mf.embedded_subtitles, \
         (SELECT d.name FROM directors d \
          JOIN media_directors md ON d.id = md.director_id \
          WHERE md.media_item_id = mi.id LIMIT 1) AS director \
         FROM media_items mi \
         LEFT JOIN media_files mf ON mf.media_item_id = mi.id \
         WHERE mi.id = $1 LIMIT 1"
    )
    .bind(&entry.media_item_id)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row_opt else {
        return Ok(None);
    };

    let item_title: String = row.get("title");
    let media_type: String = row.get("media_type");
    let duration: i32 = row.get("runtime");
    let poster_path: Option<String> = row.get("poster_path");
    let backdrop_path: Option<String> = row.get("backdrop_path");
    let file_path: Option<String> = row.get("file_path");
    let audio_tracks: Option<String> = row.get("audio_tracks");
    let audio_language: Option<String> = row.get("audio_language");
    let embedded_subtitles: Option<String> = row.get("embedded_subtitles");
    let synopsis: Option<String> = row.get("synopsis");
    let year: Option<i32> = row.get("year");
    let director: Option<String> = row.get("director");

    Ok(Some(ScheduleEntryDetails {
        entry,
        item_title,
        media_type,
        duration,
        poster_path,
        backdrop_path,
        file_path,
        audio_tracks,
        audio_language,
        embedded_subtitles,
        synopsis,
        year,
        director,
    }))
}

pub async fn get_playout_state(
    pool: &SqlitePool,
    channel_id: &str,
    current_time: DateTime<Utc>,
) -> Result<PlayoutState, sqlx::Error> {
    // 1. Find the active entry: start_time <= current_time AND effective_end_time > current_time
    // Ordered deterministically by most recent start_time DESC when entries overlap.
    let active_entry: Option<ScheduleEntry> = sqlx::query_as::<_, ScheduleEntry>(
        "SELECT se.* FROM schedule_entries se \
         JOIN schedules s ON se.schedule_id = s.id \
         WHERE s.channel_id = $1 AND datetime(se.start_time) <= datetime($2) \
         AND (CASE WHEN se.start_time = se.end_time THEN datetime(se.start_time, '+3960 seconds') ELSE datetime(se.end_time) END) > datetime($2) \
         ORDER BY datetime(se.start_time) DESC \
         LIMIT 1"
    )
    .bind(channel_id)
    .bind(current_time)
    .fetch_optional(pool)
    .await?;

    let active_details = match active_entry {
        Some(entry) => fetch_entry_details(pool, entry).await?,
        None => None,
    };

    // Calculate position in milliseconds if something is playing
    let playout_position_ms = match &active_details {
        Some(details) => {
            let start = details.entry.start_time;
            let diff = current_time.signed_duration_since(start);
            diff.num_milliseconds().max(0)
        }
        None => 0,
    };

    // 2. Find the next entry: starting at or after current_time (or active entry's effective end_time)
    let next_search_time = match &active_details {
        Some(details) => {
            if details.entry.start_time == details.entry.end_time {
                details.entry.start_time + chrono::Duration::seconds(3960)
            } else {
                details.entry.end_time
            }
        }
        None => current_time,
    };

    let next_entry: Option<ScheduleEntry> = sqlx::query_as::<_, ScheduleEntry>(
        "SELECT se.* FROM schedule_entries se \
         JOIN schedules s ON se.schedule_id = s.id \
         WHERE s.channel_id = $1 AND datetime(se.start_time) >= datetime($2) \
         ORDER BY datetime(se.start_time) ASC \
         LIMIT 1"
    )
    .bind(channel_id)
    .bind(next_search_time)
    .fetch_optional(pool)
    .await?;

    let next_details = match next_entry {
        Some(entry) => fetch_entry_details(pool, entry).await?,
        None => None,
    };

    // 3. Find the previous entry: ending at or before current_time (or active entry's start_time)
    let prev_search_time = match &active_details {
        Some(details) => details.entry.start_time,
        None => current_time,
    };

    let previous_entry: Option<ScheduleEntry> = sqlx::query_as::<_, ScheduleEntry>(
        "SELECT se.* FROM schedule_entries se \
         JOIN schedules s ON se.schedule_id = s.id \
         WHERE s.channel_id = $1 AND (CASE WHEN se.start_time = se.end_time THEN datetime(se.start_time, '+3960 seconds') ELSE datetime(se.end_time) END) <= datetime($2) \
         ORDER BY (CASE WHEN se.start_time = se.end_time THEN datetime(se.start_time, '+3960 seconds') ELSE datetime(se.end_time) END) DESC \
         LIMIT 1"
    )
    .bind(channel_id)
    .bind(prev_search_time)
    .fetch_optional(pool)
    .await?;

    let previous_details = match previous_entry {
        Some(entry) => fetch_entry_details(pool, entry).await?,
        None => None,
    };

    Ok(PlayoutState {
        channel_id: channel_id.to_string(),
        current_time,
        active_entry: active_details,
        next_entry: next_details,
        previous_entry: previous_details,
        playout_position_ms,
    })
}
