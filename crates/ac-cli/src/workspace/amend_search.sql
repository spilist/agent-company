CREATE VIRTUAL TABLE IF NOT EXISTS workspace_amendment_search USING fts5(body, tokenize='trigram case_sensitive 1');
DELETE FROM workspace_amendment_search;
INSERT INTO workspace_amendment_search(rowid, body) SELECT sequence, workspace_search_lower(body) FROM workspace_amendments;
CREATE TRIGGER IF NOT EXISTS workspace_amendment_search_insert AFTER INSERT ON workspace_amendments BEGIN
    INSERT INTO workspace_amendment_search(rowid, body) VALUES (new.sequence, workspace_search_lower(new.body));
END;
CREATE TRIGGER IF NOT EXISTS workspace_amendment_search_delete AFTER DELETE ON workspace_amendments BEGIN
    DELETE FROM workspace_amendment_search WHERE rowid = old.sequence;
END;
PRAGMA user_version = 22;
