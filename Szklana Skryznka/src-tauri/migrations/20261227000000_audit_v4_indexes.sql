-- Audit v4 performance indexes for frequent lookup and cascade columns
CREATE INDEX IF NOT EXISTS idx_actors_name ON actors(name);
CREATE INDEX IF NOT EXISTS idx_directors_name ON directors(name);
CREATE INDEX IF NOT EXISTS idx_schedule_entries_media_item_id ON schedule_entries(media_item_id);
CREATE INDEX IF NOT EXISTS idx_analysis_jobs_status_created_at ON analysis_jobs(status, created_at);
CREATE INDEX IF NOT EXISTS idx_all_movies_title ON all_movies(title);
CREATE INDEX IF NOT EXISTS idx_subtitles_lang_item ON subtitles(language, media_item_id);
