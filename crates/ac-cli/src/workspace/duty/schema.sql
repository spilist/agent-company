ALTER TABLE workspace_readings ADD COLUMN unknown_seconds INTEGER NOT NULL DEFAULT 900
    CHECK (unknown_seconds > 0 AND unknown_seconds <= 86400);
ALTER TABLE workspace_readings ADD COLUMN settle_seconds INTEGER NOT NULL DEFAULT 300
    CHECK (settle_seconds >= 0 AND settle_seconds <= 86400);
ALTER TABLE workspace_readings ADD COLUMN resumed_at TEXT;
CREATE TABLE workspace_occurrences (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    key TEXT UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('condition', 'outage')),
    source TEXT NOT NULL REFERENCES workspace_sessions(id),
    subject TEXT NOT NULL,
    cause TEXT NOT NULL CHECK (cause IN ('attention', 'unknown')),
    began_at TEXT NOT NULL,
    ended_at TEXT
) STRICT;
CREATE UNIQUE INDEX workspace_open_occurrence ON workspace_occurrences(source, kind, subject) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX workspace_outage_start ON workspace_occurrences(source, began_at) WHERE kind = 'outage';
CREATE INDEX workspace_occurrences_began ON workspace_occurrences(began_at);
PRAGMA user_version = 11;
