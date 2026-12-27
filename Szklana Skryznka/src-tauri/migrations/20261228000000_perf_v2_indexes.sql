-- Performance Audit v2: missing hot-path indexes for subtitles, analysis_jobs, and media_items
CREATE INDEX IF NOT EXISTS idx_subtitles_file_path ON subtitles(file_path);
CREATE INDEX IF NOT EXISTS idx_analysis_jobs_media_file_status ON analysis_jobs(media_file_id, status);
CREATE INDEX IF NOT EXISTS idx_media_items_created_at ON media_items(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_media_items_type_year ON media_items(media_type, year);
CREATE INDEX IF NOT EXISTS idx_media_items_poster_path ON media_items(poster_path);
