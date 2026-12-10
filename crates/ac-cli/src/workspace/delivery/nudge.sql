CREATE TABLE workspace_nudges (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads(id),
    session TEXT NOT NULL REFERENCES workspace_sessions(id),
    fingerprint TEXT NOT NULL,
    attempt TEXT NOT NULL,
    sent_at TEXT NOT NULL
) STRICT;
PRAGMA user_version = 19;
