CREATE TABLE workspace_deliveries_v12 (
    id TEXT PRIMARY KEY,
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    session TEXT NOT NULL REFERENCES workspace_sessions(id),
    generation INTEGER NOT NULL,
    document TEXT NOT NULL CHECK (json_valid(document)),
    sent_at TEXT NOT NULL,
    seen_at TEXT
) STRICT;
INSERT INTO workspace_deliveries_v12
SELECT id, thread, session, generation,
    json_set(document, '$.legacy', json_object('phase', phase, 'native_id', native_id, 'problem', problem, 'recovery', json(recovery))),
    COALESCE(submitted_at, json_extract(document, '$.created_at')), received_at
FROM workspace_deliveries;
DROP TABLE workspace_deliveries;
ALTER TABLE workspace_deliveries_v12 RENAME TO workspace_deliveries;
CREATE INDEX workspace_delivery_route ON workspace_deliveries(session, thread, generation);
DELETE FROM workspace_connectors;
ALTER TABLE workspace_connectors RENAME TO workspace_receivers;
PRAGMA user_version = 12;
