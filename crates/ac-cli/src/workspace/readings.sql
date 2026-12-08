CREATE TABLE workspace_readings (
    source TEXT NOT NULL REFERENCES workspace_sessions(id),
    subject TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('ok', 'attention', 'unknown')),
    summary TEXT NOT NULL,
    since TEXT NOT NULL,
    observed_at TEXT NOT NULL,
    valid_seconds INTEGER NOT NULL CHECK (valid_seconds > 0 AND valid_seconds <= 86400),
    PRIMARY KEY (source, subject)
) STRICT;
PRAGMA user_version = 10;
