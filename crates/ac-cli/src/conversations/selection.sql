CREATE TABLE conversation_heads (
    session_id TEXT PRIMARY KEY,
    snapshot TEXT NOT NULL REFERENCES snapshots(digest)
) STRICT;

CREATE TABLE conversation_selection (
    session_id TEXT NOT NULL REFERENCES conversation_heads(session_id),
    position INTEGER NOT NULL CHECK (position > 0),
    event_sequence INTEGER NOT NULL REFERENCES events(sequence),
    PRIMARY KEY (session_id, position),
    UNIQUE (session_id, event_sequence)
) STRICT;

PRAGMA user_version = 2;
