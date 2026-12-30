CREATE TABLE IF NOT EXISTS watched_items (
    media_type      TEXT NOT NULL,
    media_id        TEXT NOT NULL,
    name            TEXT NOT NULL,
    poster          TEXT,
    background      TEXT,
    watched_at      TEXT NOT NULL,
    PRIMARY KEY (media_type, media_id)
);

CREATE INDEX IF NOT EXISTS idx_watched_items_watched_at
    ON watched_items (watched_at DESC);
