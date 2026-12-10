CREATE TABLE IF NOT EXISTS workspace_retros (
    id TEXT PRIMARY KEY,
    thread TEXT NOT NULL UNIQUE REFERENCES workspace_threads(id),
    window_start TEXT NOT NULL,
    window_end TEXT NOT NULL,
    next_proposal TEXT NOT NULL,
    created_at TEXT NOT NULL
) STRICT;
INSERT OR IGNORE INTO workspace_settings (key, value) VALUES ('retro_hour_kst', 9);
INSERT OR IGNORE INTO workspace_settings (key, value) VALUES ('retro_minute_kst', 0);
INSERT OR IGNORE INTO workspace_settings (key, value) VALUES ('retro_period_hours', 24);
INSERT OR IGNORE INTO workspace_settings (key, value) VALUES ('retro_install_unix', 0);
PRAGMA user_version = 22;
