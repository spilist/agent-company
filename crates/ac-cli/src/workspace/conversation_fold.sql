CREATE TABLE IF NOT EXISTS workspace_conversation_folds (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads(id),
    digest TEXT,
    revision INTEGER NOT NULL CHECK (revision > 0)
);

CREATE TABLE IF NOT EXISTS workspace_publication_reads (
    actor TEXT NOT NULL,
    publication TEXT NOT NULL REFERENCES workspace_publications(id),
    PRIMARY KEY (actor, publication)
);
