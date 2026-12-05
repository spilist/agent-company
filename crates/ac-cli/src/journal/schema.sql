CREATE TABLE missions (
    id TEXT PRIMARY KEY,
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;

CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    mission TEXT NOT NULL REFERENCES missions(id),
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;

CREATE INDEX mission_tasks ON tasks(mission);

CREATE TABLE journal (
    sequence INTEGER PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    object TEXT NOT NULL,
    request TEXT NOT NULL CHECK (json_valid(request)),
    receipt TEXT NOT NULL CHECK (json_valid(receipt))
) STRICT;

PRAGMA user_version = 1;
