CREATE TABLE IF NOT EXISTS workspace_report_gates (report TEXT PRIMARY KEY, status TEXT NOT NULL CHECK (status IN ('pass', 'fail', 'not_run')), observation TEXT NOT NULL, recorded_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS workspace_promise_sources (
    promise TEXT PRIMARY KEY REFERENCES workspace_promises(id),
    session TEXT NOT NULL,
    event TEXT NOT NULL,
    snapshot TEXT NOT NULL
);
PRAGMA user_version = 27;
