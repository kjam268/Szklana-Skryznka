-- Persist per-subtitle auto-sync / manual calibration offset in milliseconds.
-- NULL means not yet auto-synced; 0 or +/-N means calibrated and cached.
ALTER TABLE subtitles ADD COLUMN sync_offset_ms INTEGER;
