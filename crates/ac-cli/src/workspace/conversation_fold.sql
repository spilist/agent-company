CREATE TABLE IF NOT EXISTS workspace_conversation_folds (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads(id),
    digest TEXT,
    revision INTEGER NOT NULL CHECK (revision > 0)
);

CREATE TABLE IF NOT EXISTS workspace_answer_reads (
    actor TEXT NOT NULL,
    comment TEXT NOT NULL,
    version INTEGER NOT NULL,
    PRIMARY KEY (actor, comment)
);
INSERT OR IGNORE INTO workspace_answer_reads(actor,comment,version)
SELECT '','',coalesce(max(sequence),0) FROM workspace_requests;

CREATE TABLE IF NOT EXISTS workspace_publication_reads (
    actor TEXT NOT NULL,
    publication TEXT NOT NULL REFERENCES workspace_publications(id),
    PRIMARY KEY (actor, publication)
);
