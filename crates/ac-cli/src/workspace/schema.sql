CREATE TABLE workspace_sessions (
    id TEXT PRIMARY KEY,
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;

CREATE TABLE workspace_threads (
    task TEXT PRIMARY KEY REFERENCES tasks(id),
    session TEXT NOT NULL REFERENCES workspace_sessions(id)
) STRICT;

CREATE TABLE workspace_comments (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    task TEXT NOT NULL,
    actor TEXT NOT NULL,
    body TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    source TEXT NOT NULL CHECK (json_valid(source)),
    digest TEXT NOT NULL
) STRICT;

CREATE INDEX workspace_task_comments ON workspace_comments(task, sequence);

CREATE TABLE workspace_acknowledgements (
    session TEXT NOT NULL REFERENCES workspace_sessions(id),
    comment TEXT NOT NULL REFERENCES workspace_comments(id),
    recorded_at TEXT NOT NULL,
    PRIMARY KEY(session, comment)
) STRICT;

CREATE TABLE workspace_requests (
    sequence INTEGER PRIMARY KEY,
    key TEXT NOT NULL UNIQUE,
    request TEXT NOT NULL CHECK (json_valid(request)),
    receipt TEXT NOT NULL CHECK (json_valid(receipt))
) STRICT;

PRAGMA user_version = 2;
