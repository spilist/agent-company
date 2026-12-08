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
