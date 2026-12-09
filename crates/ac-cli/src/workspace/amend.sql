CREATE TABLE workspace_amendments (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    comment TEXT NOT NULL REFERENCES workspace_comments(id),
    body TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    source TEXT NOT NULL CHECK (json_valid(source)),
    digest TEXT NOT NULL
) STRICT;
CREATE INDEX workspace_comment_amendments ON workspace_amendments(comment, sequence);
ALTER TABLE workspace_acknowledgements ADD COLUMN amendment INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 13;
