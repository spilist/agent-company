CREATE TABLE IF NOT EXISTS workspace_tool_receipts (
    token TEXT PRIMARY KEY,
    actor TEXT NOT NULL,
    provider_session TEXT NOT NULL,
    tool_id TEXT NOT NULL,
    transcript TEXT NOT NULL,
    command_digest TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    closed INTEGER NOT NULL CHECK (closed IN (0,1)),
    UNIQUE(actor, provider_session, tool_id)
) STRICT;
CREATE TABLE IF NOT EXISTS workspace_tool_claims (
    task TEXT PRIMARY KEY,
    invocation_token TEXT NOT NULL,
    actor TEXT NOT NULL,
    provider_session TEXT NOT NULL,
    tool_id TEXT NOT NULL,
    transcript TEXT NOT NULL,
    command_digest TEXT NOT NULL,
    request_digest TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending','ready','partial','unknown')),
    head_digest TEXT,
    reason TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS workspace_tool_closed (
    actor TEXT NOT NULL,
    provider_session TEXT NOT NULL,
    tool_id TEXT NOT NULL,
    PRIMARY KEY(actor,provider_session,tool_id)
) STRICT;
PRAGMA user_version = 25;
