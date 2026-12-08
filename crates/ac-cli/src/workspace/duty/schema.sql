ALTER TABLE workspace_readings ADD COLUMN unknown_seconds INTEGER NOT NULL DEFAULT 900
    CHECK (unknown_seconds > 0 AND unknown_seconds <= 86400);
CREATE TABLE workspace_occurrences (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source TEXT NOT NULL REFERENCES workspace_sessions(id),
    subject TEXT NOT NULL,
    cause TEXT NOT NULL CHECK (cause IN ('attention', 'unknown')),
    began_at TEXT NOT NULL,
    ended_at TEXT
) STRICT;
CREATE UNIQUE INDEX workspace_open_occurrence ON workspace_occurrences(source, subject) WHERE ended_at IS NULL;
CREATE INDEX workspace_occurrences_began ON workspace_occurrences(began_at);
PRAGMA user_version = 11;
