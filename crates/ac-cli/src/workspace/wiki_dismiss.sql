CREATE TABLE IF NOT EXISTS workspace_wiki_dismissals (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads(id),
    reason TEXT NOT NULL,
    actor TEXT NOT NULL,
    recorded_at TEXT NOT NULL
) STRICT;
PRAGMA user_version = 25;
