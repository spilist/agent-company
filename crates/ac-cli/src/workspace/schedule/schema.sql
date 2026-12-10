CREATE TABLE IF NOT EXISTS workspace_schedules (
    device TEXT PRIMARY KEY,
    interval_seconds INTEGER NOT NULL CHECK (interval_seconds > 0 AND interval_seconds <= 86400),
    next_due_at INTEGER NOT NULL,
    last_started_at INTEGER,
    last_finished_at INTEGER,
    last_result TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS workspace_schedule_runs (
    device TEXT NOT NULL REFERENCES workspace_schedules(device),
    due_at INTEGER NOT NULL,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    result TEXT,
    PRIMARY KEY (device, due_at)
) STRICT;
PRAGMA user_version = 23;
