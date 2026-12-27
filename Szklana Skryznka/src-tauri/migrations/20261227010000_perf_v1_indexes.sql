-- Performance Audit v1 indexes for background worker, scheduling & suggestions
CREATE INDEX IF NOT EXISTS idx_media_files_qs_done_created ON media_files(quality_score_done, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_media_files_video_codec ON media_files(video_codec);
CREATE INDEX IF NOT EXISTS idx_schedule_entries_sched_time ON schedule_entries(schedule_id, start_time, end_time);
CREATE INDEX IF NOT EXISTS idx_all_movies_rating ON all_movies(rating DESC);
