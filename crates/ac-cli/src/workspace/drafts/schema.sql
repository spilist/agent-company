CREATE TABLE workspace_drafts (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    owner TEXT NOT NULL,
    revision INTEGER NOT NULL,
    command TEXT NOT NULL CHECK (json_valid(command)),
    written_at TEXT NOT NULL,
    revised_at TEXT NOT NULL
) STRICT;
PRAGMA user_version = 14;
