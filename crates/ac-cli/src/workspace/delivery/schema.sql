CREATE TABLE workspace_deliveries (
    id TEXT PRIMARY KEY,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    session TEXT NOT NULL REFERENCES workspace_sessions(id),
    generation INTEGER NOT NULL,
    document TEXT NOT NULL CHECK (json_valid(document)),
    phase TEXT NOT NULL CHECK (phase IN ('uncertain','submitted','received','stale','retryable')),
    native_id TEXT,
    submitted_at TEXT,
    received_at TEXT,
    problem TEXT,
    recovery TEXT CHECK (recovery IS NULL OR json_valid(recovery))
) STRICT;

CREATE INDEX workspace_delivery_route ON workspace_deliveries(session, thread, generation);

CREATE TABLE workspace_delivery_requests (
    key TEXT PRIMARY KEY,
    request TEXT NOT NULL CHECK (json_valid(request)),
    receipt TEXT NOT NULL CHECK (json_valid(receipt))
) STRICT;

CREATE TABLE workspace_connectors (
    session TEXT PRIMARY KEY REFERENCES workspace_sessions(id),
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;

PRAGMA user_version = 5;
