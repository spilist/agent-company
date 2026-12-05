CREATE TABLE workspace_proposals (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    task TEXT NOT NULL REFERENCES tasks(id),
    document TEXT NOT NULL CHECK (json_valid(document))
) STRICT;

CREATE TABLE workspace_publications (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    task TEXT NOT NULL REFERENCES tasks(id),
    proposal TEXT NOT NULL UNIQUE REFERENCES workspace_proposals(id),
    state TEXT NOT NULL CHECK (state IN ('pending', 'published', 'conflict', 'superseded')),
    document TEXT NOT NULL CHECK (json_valid(document)),
    resolved_at TEXT,
    problem TEXT
) STRICT;

CREATE UNIQUE INDEX one_pending_publication_per_task ON workspace_publications(task) WHERE state = 'pending';

CREATE TABLE workspace_wiki_heads (
    task TEXT PRIMARY KEY REFERENCES tasks(id),
    publication TEXT NOT NULL REFERENCES workspace_publications(id)
) STRICT;

PRAGMA user_version = 3;
