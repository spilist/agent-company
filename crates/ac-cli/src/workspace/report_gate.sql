CREATE TABLE IF NOT EXISTS workspace_report_gates (report TEXT PRIMARY KEY, status TEXT NOT NULL CHECK (status IN ('pass', 'fail', 'not_run')), observation TEXT NOT NULL, recorded_at TEXT NOT NULL);
