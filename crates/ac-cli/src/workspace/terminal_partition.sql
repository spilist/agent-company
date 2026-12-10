CREATE TABLE IF NOT EXISTS workspace_terminal_partitions (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    session TEXT NOT NULL,
    input INTEGER NOT NULL,
    source_digest TEXT NOT NULL,
    source_text TEXT NOT NULL,
    previous TEXT REFERENCES workspace_terminal_partitions(id),
    recorded_at TEXT NOT NULL,
    spans TEXT NOT NULL,
    versions TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS workspace_terminal_partition_source ON workspace_terminal_partitions(session, input, sequence);
PRAGMA user_version = 29;
