-- LAFLIX initial schema.
-- All timestamps are RFC 3339 UTC strings. User-data tables are scoped by
-- profile_id; a single local "default" profile is seeded and used unless
-- profiles are added later.

CREATE TABLE IF NOT EXISTS users (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    is_default  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS profiles (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    avatar_color TEXT,
    is_default   INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT NOT NULL
);

INSERT OR IGNORE INTO users (id, name, created_at, is_default)
VALUES ('local', 'Local User', '2026-01-01T00:00:00Z', 1);

INSERT OR IGNORE INTO profiles (id, user_id, name, avatar_color, is_default, created_at)
VALUES ('default', 'local', 'Default', '#E50914', 1, '2026-01-01T00:00:00Z');

CREATE TABLE IF NOT EXISTS addons (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    version         TEXT NOT NULL,
    description     TEXT,
    logo            TEXT,
    background      TEXT,
    url             TEXT NOT NULL,
    manifest_url    TEXT NOT NULL,
    manifest_json   TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    status          TEXT NOT NULL DEFAULT 'connected',
    last_error      TEXT,
    last_checked_at TEXT,
    installed_at    TEXT NOT NULL,
    permissions_json TEXT NOT NULL,
    config_json     TEXT NOT NULL DEFAULT '{}',
    configured_url  TEXT
);

CREATE TABLE IF NOT EXISTS providers (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,
    name        TEXT NOT NULL,
    config_json TEXT NOT NULL,
    enabled     INTEGER NOT NULL DEFAULT 1,
    priority    INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS watchlist (
    profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    media_id    TEXT NOT NULL,
    media_type  TEXT NOT NULL,
    name        TEXT NOT NULL,
    poster      TEXT,
    year        TEXT,
    addon_id    TEXT,
    added_at    TEXT NOT NULL,
    PRIMARY KEY (profile_id, media_id, media_type)
);

CREATE TABLE IF NOT EXISTS favorites (
    profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    media_id    TEXT NOT NULL,
    media_type  TEXT NOT NULL,
    name        TEXT NOT NULL,
    poster      TEXT,
    year        TEXT,
    addon_id    TEXT,
    added_at    TEXT NOT NULL,
    PRIMARY KEY (profile_id, media_id, media_type)
);

CREATE TABLE IF NOT EXISTS playback_progress (
    profile_id       TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    media_id         TEXT NOT NULL,
    media_type       TEXT NOT NULL,
    title            TEXT NOT NULL,
    poster           TEXT,
    year             TEXT,
    addon_id         TEXT,
    episode_id       TEXT,
    season           INTEGER,
    episode          INTEGER,
    episode_title    TEXT,
    position_seconds REAL NOT NULL DEFAULT 0,
    duration_seconds REAL NOT NULL DEFAULT 0,
    completed        INTEGER NOT NULL DEFAULT 0,
    updated_at       TEXT NOT NULL,
    PRIMARY KEY (profile_id, media_id, media_type)
);

CREATE INDEX IF NOT EXISTS idx_progress_updated ON playback_progress (profile_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS watch_history (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    profile_id       TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    media_id         TEXT NOT NULL,
    media_type       TEXT NOT NULL,
    title            TEXT NOT NULL,
    poster           TEXT,
    episode_id       TEXT,
    season           INTEGER,
    episode          INTEGER,
    episode_title    TEXT,
    watched_at       TEXT NOT NULL,
    duration_seconds REAL,
    completed        INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_history_watched ON watch_history (profile_id, watched_at DESC);

CREATE TABLE IF NOT EXISTS collections (
    id          TEXT PRIMARY KEY,
    profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS collection_items (
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    media_id      TEXT NOT NULL,
    media_type    TEXT NOT NULL,
    name          TEXT NOT NULL,
    poster        TEXT,
    year          TEXT,
    addon_id      TEXT,
    position      INTEGER NOT NULL DEFAULT 0,
    added_at      TEXT NOT NULL,
    PRIMARY KEY (collection_id, media_id, media_type)
);

CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS search_history (
    profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    query       TEXT NOT NULL,
    searched_at TEXT NOT NULL,
    PRIMARY KEY (profile_id, query)
);

CREATE INDEX IF NOT EXISTS idx_search_history_time ON search_history (profile_id, searched_at DESC);

CREATE TABLE IF NOT EXISTS cache_metadata (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    expires_at  TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    size_bytes  INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_cache_expires ON cache_metadata (expires_at);
