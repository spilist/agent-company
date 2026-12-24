CREATE TABLE IF NOT EXISTS containers (
    id INTEGER PRIMARY KEY,
    length INTEGER NOT NULL CHECK (length >= 0),
    digest TEXT NOT NULL,
    apart_from INTEGER REFERENCES containers(id)
) STRICT;

CREATE TABLE IF NOT EXISTS stored_snapshots (
    digest TEXT PRIMARY KEY,
    container INTEGER NOT NULL REFERENCES containers(id),
    length INTEGER NOT NULL CHECK (length >= 0)
) STRICT;

CREATE INDEX IF NOT EXISTS container_snapshots ON stored_snapshots (container, length);

CREATE TABLE event_lines (
    event_sequence INTEGER NOT NULL REFERENCES events(sequence),
    container INTEGER NOT NULL REFERENCES containers(id),
    line INTEGER NOT NULL CHECK (line > 0),
    since INTEGER NOT NULL CHECK (since >= line),
    PRIMARY KEY (event_sequence, container, line)
) STRICT, WITHOUT ROWID;

CREATE VIEW occurrences AS
SELECT s.digest AS snapshot, e.line, e.event_sequence
FROM event_lines e
JOIN stored_snapshots l ON l.container = e.container
JOIN snapshots s ON s.digest = l.digest AND s.records >= e.since;

PRAGMA user_version = 3;
