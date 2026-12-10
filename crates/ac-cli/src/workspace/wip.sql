CREATE TABLE IF NOT EXISTS workspace_settings (
    key TEXT PRIMARY KEY,
    value INTEGER NOT NULL
) STRICT;
INSERT OR IGNORE INTO workspace_settings (key, value) VALUES ('max_open_goals', 5);
PRAGMA user_version = 18;
