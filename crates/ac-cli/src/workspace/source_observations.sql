CREATE TABLE workspace_source_observations (
    id TEXT PRIMARY KEY,
    session TEXT NOT NULL,
    event TEXT NOT NULL,
    snapshot TEXT NOT NULL,
    content_digest TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind = 'human_attestation'),
    actor TEXT NOT NULL CHECK(actor = 'commander'),
    evidence TEXT NOT NULL CHECK(json_valid(evidence)),
    recorded_at TEXT NOT NULL
) STRICT;
CREATE INDEX workspace_source_identity ON workspace_source_observations(session,event,snapshot,content_digest);
PRAGMA user_version = 8;
