CREATE TABLE workspace_holds (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads(id),
    seconds INTEGER NOT NULL CHECK (seconds > 0 AND seconds <= 86400),
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;
PRAGMA user_version = 9;
