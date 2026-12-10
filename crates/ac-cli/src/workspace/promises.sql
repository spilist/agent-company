CREATE TABLE IF NOT EXISTS workspace_promises (
    id TEXT PRIMARY KEY REFERENCES workspace_comments(id),
    source TEXT NOT NULL REFERENCES workspace_comments(id),
    source_digest TEXT NOT NULL,
    deadline TEXT NOT NULL,
    resolution TEXT REFERENCES workspace_comments(id),
    evidence TEXT,
    reason TEXT
);
PRAGMA user_version = 17;
CREATE TABLE IF NOT EXISTS workspace_message_outcomes (
    id TEXT PRIMARY KEY,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    source TEXT NOT NULL REFERENCES workspace_comments(id),
    kind TEXT NOT NULL,
    reference TEXT NOT NULL,
    reason TEXT
);
