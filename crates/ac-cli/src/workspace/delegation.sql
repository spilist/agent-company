ALTER TABLE workspace_threads RENAME TO workspace_routes_legacy;
CREATE TABLE workspace_threads (
    id TEXT PRIMARY KEY,
    target_key TEXT NOT NULL UNIQUE,
    target TEXT NOT NULL CHECK(json_valid(target)),
    revision INTEGER NOT NULL CHECK(revision > 0),
    generation INTEGER NOT NULL CHECK(generation > 0),
    session TEXT REFERENCES workspace_sessions(id)
) STRICT;
INSERT INTO workspace_threads
SELECT tasks.id, 'task:' || tasks.id, json_object('kind','task','id',tasks.id), 1, 1, routes.session
FROM tasks LEFT JOIN workspace_routes_legacy AS routes ON routes.task = tasks.id;
DROP TABLE workspace_routes_legacy;
CREATE TRIGGER workspace_new_task AFTER INSERT ON tasks BEGIN
    INSERT INTO workspace_threads VALUES(new.id, 'task:' || new.id, json_object('kind','task','id',new.id),1,1,NULL);
END;
CREATE TABLE workspace_contexts (
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    revision INTEGER NOT NULL,
    document TEXT NOT NULL CHECK(json_valid(document)),
    PRIMARY KEY(thread, revision)
) STRICT;
ALTER TABLE workspace_comments RENAME COLUMN task TO thread;
CREATE TABLE workspace_grants (
    id TEXT PRIMARY KEY,
    session TEXT NOT NULL REFERENCES workspace_sessions(id),
    document TEXT NOT NULL CHECK(json_valid(document)),
    revoked_at TEXT,
    revocation_reason TEXT
) STRICT;

CREATE TABLE workspace_proposals_v4 (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    document TEXT NOT NULL CHECK(json_valid(document))
) STRICT;
INSERT INTO workspace_proposals_v4 SELECT sequence,id,task,document FROM workspace_proposals;
CREATE TABLE workspace_publications_v4 (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    proposal TEXT NOT NULL UNIQUE REFERENCES workspace_proposals_v4(id),
    state TEXT NOT NULL CHECK(state IN ('pending','published','conflict','superseded')),
    document TEXT NOT NULL CHECK(json_valid(document)),
    resolved_at TEXT,
    problem TEXT
) STRICT;
INSERT INTO workspace_publications_v4
SELECT sequence,id,task,proposal,
    CASE WHEN state = 'pending' THEN 'superseded' ELSE state END,
    document,
    CASE WHEN state = 'pending' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') ELSE resolved_at END,
    CASE WHEN state = 'pending' THEN 'Legacy conversation coverage is unknown; prepare a new evidenced proposal.' ELSE problem END
FROM workspace_publications;
CREATE TABLE workspace_wiki_heads_v4 (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads(id),
    publication TEXT NOT NULL REFERENCES workspace_publications_v4(id)
) STRICT;
INSERT INTO workspace_wiki_heads_v4 SELECT task,publication FROM workspace_wiki_heads;
DROP TABLE workspace_wiki_heads;
DROP TABLE workspace_publications;
DROP TABLE workspace_proposals;
ALTER TABLE workspace_proposals_v4 RENAME TO workspace_proposals;
ALTER TABLE workspace_publications_v4 RENAME TO workspace_publications;
ALTER TABLE workspace_wiki_heads_v4 RENAME TO workspace_wiki_heads;
CREATE UNIQUE INDEX one_pending_publication_per_thread ON workspace_publications(thread) WHERE state = 'pending';
CREATE TABLE workspace_reviews (
    id TEXT PRIMARY KEY,
    proposal TEXT NOT NULL REFERENCES workspace_proposals(id),
    context TEXT NOT NULL,
    document TEXT NOT NULL CHECK(json_valid(document)),
    UNIQUE(proposal, context)
) STRICT;
CREATE TABLE workspace_dispositions (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    review TEXT NOT NULL REFERENCES workspace_reviews(id),
    document TEXT NOT NULL CHECK(json_valid(document))
) STRICT;
PRAGMA user_version = 4;
