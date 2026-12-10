ALTER TABLE workspace_promises ADD COLUMN outcome_kind TEXT;
ALTER TABLE workspace_promises ADD COLUMN outcome_reference TEXT;
ALTER TABLE workspace_promises ADD COLUMN outcome_phase TEXT;
ALTER TABLE workspace_promises ADD COLUMN notified_at TEXT;
PRAGMA user_version = 22;
