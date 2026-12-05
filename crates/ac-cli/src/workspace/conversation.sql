-- Rebuild the foreign-key graph inside the migration transaction. The old
-- target_key uniqueness encoded one conversation per parent, not an identity.
DROP TRIGGER workspace_new_task;
CREATE TABLE workspace_threads_v6 (
    id TEXT PRIMARY KEY,
    target_key TEXT NOT NULL,
    target TEXT NOT NULL CHECK(json_valid(target)),
    revision INTEGER NOT NULL CHECK(revision > 0),
    generation INTEGER NOT NULL CHECK(generation > 0),
    session TEXT REFERENCES workspace_sessions(id),
    route_role TEXT CHECK(route_role IS NULL OR route_role = 'main')
) STRICT;
INSERT INTO workspace_threads_v6 SELECT *,NULL FROM workspace_threads;
CREATE TABLE workspace_contexts_v6 (
    thread TEXT NOT NULL REFERENCES workspace_threads_v6(id),
    revision INTEGER NOT NULL,
    document TEXT NOT NULL CHECK(json_valid(document)),
    PRIMARY KEY(thread,revision)
) STRICT;
INSERT INTO workspace_contexts_v6 SELECT * FROM workspace_contexts;
CREATE TABLE workspace_proposals_v6 (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads_v6(id),
    document TEXT NOT NULL CHECK(json_valid(document))
) STRICT;
INSERT INTO workspace_proposals_v6 SELECT * FROM workspace_proposals;
CREATE TABLE workspace_publications_v6 (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads_v6(id),
    proposal TEXT NOT NULL UNIQUE REFERENCES workspace_proposals_v6(id),
    state TEXT NOT NULL CHECK(state IN ('pending','published','conflict','superseded')),
    document TEXT NOT NULL CHECK(json_valid(document)),
    resolved_at TEXT,
    problem TEXT
) STRICT;
INSERT INTO workspace_publications_v6 SELECT * FROM workspace_publications;
CREATE TABLE workspace_wiki_heads_v6 (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads_v6(id),
    publication TEXT NOT NULL REFERENCES workspace_publications_v6(id)
) STRICT;
INSERT INTO workspace_wiki_heads_v6 SELECT * FROM workspace_wiki_heads;
CREATE TABLE workspace_reviews_v6 (
    id TEXT PRIMARY KEY,
    proposal TEXT NOT NULL REFERENCES workspace_proposals_v6(id),
    context TEXT NOT NULL,
    document TEXT NOT NULL CHECK(json_valid(document)),
    UNIQUE(proposal,context)
) STRICT;
INSERT INTO workspace_reviews_v6 SELECT * FROM workspace_reviews;
CREATE TABLE workspace_dispositions_v6 (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    review TEXT NOT NULL REFERENCES workspace_reviews_v6(id),
    document TEXT NOT NULL CHECK(json_valid(document))
) STRICT;
INSERT INTO workspace_dispositions_v6 SELECT * FROM workspace_dispositions;
CREATE TABLE workspace_deliveries_v6 (
    id TEXT PRIMARY KEY,
    thread TEXT NOT NULL REFERENCES workspace_threads_v6(id),
    session TEXT NOT NULL REFERENCES workspace_sessions(id),
    generation INTEGER NOT NULL,
    document TEXT NOT NULL CHECK(json_valid(document)),
    phase TEXT NOT NULL CHECK(phase IN ('uncertain','submitted','received','stale','retryable')),
    native_id TEXT,
    submitted_at TEXT,
    received_at TEXT,
    problem TEXT,
    recovery TEXT CHECK(recovery IS NULL OR json_valid(recovery))
) STRICT;
INSERT INTO workspace_deliveries_v6 SELECT * FROM workspace_deliveries;
DROP TABLE workspace_dispositions;
DROP TABLE workspace_reviews;
DROP TABLE workspace_wiki_heads;
DROP TABLE workspace_publications;
DROP TABLE workspace_proposals;
DROP TABLE workspace_contexts;
DROP TABLE workspace_deliveries;
DROP TABLE workspace_threads;
ALTER TABLE workspace_threads_v6 RENAME TO workspace_threads;
ALTER TABLE workspace_contexts_v6 RENAME TO workspace_contexts;
ALTER TABLE workspace_proposals_v6 RENAME TO workspace_proposals;
ALTER TABLE workspace_publications_v6 RENAME TO workspace_publications;
ALTER TABLE workspace_wiki_heads_v6 RENAME TO workspace_wiki_heads;
ALTER TABLE workspace_reviews_v6 RENAME TO workspace_reviews;
ALTER TABLE workspace_dispositions_v6 RENAME TO workspace_dispositions;
ALTER TABLE workspace_deliveries_v6 RENAME TO workspace_deliveries;
CREATE INDEX workspace_threads_target ON workspace_threads(target_key);
CREATE UNIQUE INDEX one_pending_publication_per_thread ON workspace_publications(thread) WHERE state = 'pending';
CREATE INDEX workspace_delivery_route ON workspace_deliveries(session,thread,generation);
CREATE TRIGGER workspace_new_task AFTER INSERT ON tasks BEGIN
    INSERT INTO workspace_threads(id,target_key,target,revision,generation,session)
    VALUES(new.id,'task:' || new.id,json_object('kind','task','id',new.id),1,1,NULL);
END;

CREATE TABLE workspace_commissions (
    id TEXT PRIMARY KEY,
    role TEXT NOT NULL CHECK(role = 'main'),
    document TEXT NOT NULL CHECK(json_valid(document)),
    generation INTEGER NOT NULL DEFAULT 0 CHECK(generation >= 0),
    session TEXT REFERENCES workspace_sessions(id),
    revoked_at TEXT,
    revocation_reason TEXT
) STRICT;
CREATE UNIQUE INDEX one_active_commission_per_role ON workspace_commissions(role) WHERE revoked_at IS NULL;
CREATE TABLE workspace_frames (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    document TEXT NOT NULL CHECK(json_valid(document))
) STRICT;
CREATE TABLE workspace_questions (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    supersedes TEXT UNIQUE REFERENCES workspace_questions(id),
    document TEXT NOT NULL CHECK(json_valid(document))
) STRICT;
CREATE TABLE workspace_answers (
    id TEXT PRIMARY KEY REFERENCES workspace_comments(id),
    question TEXT NOT NULL UNIQUE REFERENCES workspace_questions(id)
) STRICT;
CREATE TABLE workspace_interpretations (
    sequence INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    document TEXT NOT NULL CHECK(json_valid(document))
) STRICT;
CREATE TABLE workspace_images (
    id TEXT PRIMARY KEY,
    mime TEXT NOT NULL,
    bytes BLOB NOT NULL,
    actor TEXT NOT NULL,
    recorded_at TEXT NOT NULL
) STRICT;
PRAGMA user_version = 6;
