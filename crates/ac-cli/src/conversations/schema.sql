CREATE TABLE snapshots (
    digest TEXT PRIMARY KEY,
    original_path TEXT NOT NULL,
    session_id TEXT NOT NULL,
    source_bytes INTEGER NOT NULL CHECK (source_bytes >= 0),
    consumed_bytes INTEGER NOT NULL CHECK (consumed_bytes BETWEEN 0 AND source_bytes),
    records INTEGER NOT NULL CHECK (records >= 0),
    selected_events INTEGER NOT NULL CHECK (selected_events >= 0),
    received_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
) STRICT;

CREATE TABLE events (
    sequence INTEGER PRIMARY KEY,
    session_id TEXT NOT NULL,
    event_id TEXT NOT NULL,
    timestamp TEXT NOT NULL,
    event_json TEXT NOT NULL,
    UNIQUE (session_id, event_id)
) STRICT;

CREATE INDEX conversation_order ON events (session_id, timestamp, sequence);

CREATE TABLE occurrences (
    snapshot TEXT NOT NULL REFERENCES snapshots(digest),
    line INTEGER NOT NULL CHECK (line > 0),
    event_sequence INTEGER NOT NULL REFERENCES events(sequence),
    PRIMARY KEY (snapshot, line)
) STRICT;

CREATE INDEX event_sources ON occurrences (event_sequence);

CREATE TABLE source_heads (
    path TEXT PRIMARY KEY,
    snapshot TEXT NOT NULL REFERENCES snapshots(digest)
) STRICT;

PRAGMA user_version = 1;
