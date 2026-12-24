-- Performance indexes eliminating full-table scans on deduplication, scheduling, and playback history
CREATE INDEX IF NOT EXISTS idx_media_files_checksum ON media_files(checksum);
CREATE INDEX IF NOT EXISTS idx_schedules_channel_id ON schedules(channel_id);
CREATE INDEX IF NOT EXISTS idx_playback_history_item_chan_time ON playback_history(media_item_id, channel_id, aired_at);
CREATE INDEX IF NOT EXISTS idx_media_items_imdb_id ON media_items(imdb_id);
