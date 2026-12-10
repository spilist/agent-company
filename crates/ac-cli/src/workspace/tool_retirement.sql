-- A retired provider identity can never mint another receipt. One marker is
-- permitted per already registered provider session, not per tool invocation.
CREATE TABLE IF NOT EXISTS workspace_retired_tool_sessions (
    provider_session TEXT PRIMARY KEY,
    retired_by TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    compacted_tombstones INTEGER NOT NULL CHECK(compacted_tombstones >= 0),
    abandoned_unconfirmed INTEGER NOT NULL CHECK(abandoned_unconfirmed IN (0,1))
) STRICT;
PRAGMA user_version = 33;
