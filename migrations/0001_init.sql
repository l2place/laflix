PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS addons (
    id              TEXT PRIMARY KEY,
    manifest_url    TEXT NOT NULL,
    manifest_json   TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    installed_at    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key             TEXT PRIMARY KEY,
    value_json      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS library_items (
    media_type      TEXT NOT NULL,
    media_id        TEXT NOT NULL,
    name            TEXT NOT NULL,
    poster          TEXT,
    background      TEXT,
    kind            TEXT NOT NULL CHECK (kind IN ('watchlist', 'favorite')),
    created_at      TEXT NOT NULL,
    PRIMARY KEY (media_type, media_id, kind)
);

CREATE TABLE IF NOT EXISTS watch_progress (
    media_type       TEXT NOT NULL,
    media_id         TEXT NOT NULL,
    name             TEXT NOT NULL,
    poster           TEXT,
    position_seconds REAL NOT NULL DEFAULT 0,
    duration_seconds REAL,
    updated_at       TEXT NOT NULL,
    PRIMARY KEY (media_type, media_id)
);

CREATE TABLE IF NOT EXISTS watch_history (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    media_type      TEXT NOT NULL,
    media_id        TEXT NOT NULL,
    name            TEXT NOT NULL,
    poster          TEXT,
    watched_at      TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_watch_history_watched_at
    ON watch_history (watched_at DESC);
