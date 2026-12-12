CREATE TABLE IF NOT EXISTS workspace_conversation_folds (
    thread TEXT PRIMARY KEY REFERENCES workspace_threads(id),
    digest TEXT,
    revision INTEGER NOT NULL CHECK (revision > 0)
);
