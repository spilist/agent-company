CREATE TABLE IF NOT EXISTS workspace_report_gates (report TEXT PRIMARY KEY, status TEXT NOT NULL CHECK (status IN ('pass', 'fail', 'not_run')), observation TEXT NOT NULL, recorded_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS workspace_verification_receipts (report TEXT PRIMARY KEY, commit_oid TEXT, tree TEXT, fingerprint TEXT, millis INTEGER, reason TEXT, recorded_at TEXT NOT NULL) STRICT;
