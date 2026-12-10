CREATE TABLE IF NOT EXISTS workspace_partitions (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    source TEXT NOT NULL REFERENCES workspace_comments(id),
    source_digest TEXT NOT NULL,
    previous TEXT REFERENCES workspace_partitions(id),
    actor TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    spans TEXT NOT NULL,
    versions TEXT NOT NULL
);
PRAGMA user_version = 20;
