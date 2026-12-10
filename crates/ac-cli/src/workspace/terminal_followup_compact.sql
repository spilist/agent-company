-- Preserve an explicit unknown-history marker when acknowledged observations are compacted.
CREATE TABLE workspace_terminal_followup_compacted (
    task TEXT PRIMARY KEY,
    count INTEGER NOT NULL CHECK(count > 0),
    last_id TEXT NOT NULL
) STRICT;
CREATE TABLE workspace_terminal_followup_compacted_ack (
    task TEXT NOT NULL,
    session TEXT NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY(task,session)
) STRICT;
-- Older candidate builds exposed later input on lineage alone. Purge that text
-- and reprocess conservatively before any task may report against it.
DELETE FROM workspace_terminal_followup_heads WHERE task IN (
    SELECT task FROM workspace_terminal_followups WHERE state='ready' AND prior_tool!=later_tool
);
UPDATE workspace_terminal_followups SET state='pending',head_digest=NULL,source_digest=NULL,source=NULL,reason=NULL
WHERE state='ready' AND prior_tool!=later_tool;
PRAGMA user_version = 27;
