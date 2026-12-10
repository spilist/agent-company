CREATE TABLE IF NOT EXISTS workspace_terminal_openings (
    key TEXT PRIMARY KEY,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    actor TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('uncertain', 'opened')),
    host TEXT,
    pane TEXT
) STRICT;
PRAGMA user_version = 21;
