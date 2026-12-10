-- Candidates are created while the later tool invocation is registered. A task
-- remains fenced until its recipient has received or acknowledged the result.
CREATE TABLE workspace_terminal_followups (
    id TEXT PRIMARY KEY,
    task TEXT NOT NULL,
    invocation_token TEXT NOT NULL,
    source_actor TEXT NOT NULL,
    provider_session TEXT NOT NULL,
    prior_tool TEXT NOT NULL,
    later_tool TEXT NOT NULL,
    transcript TEXT NOT NULL,
    command_digest TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('pending','ready','unknown','irrelevant')),
    head_digest TEXT,
    source_digest TEXT,
    source TEXT,
    reason TEXT,
    UNIQUE(task, invocation_token)
) STRICT;
CREATE INDEX terminal_followups_pending ON workspace_terminal_followups(state, id);
CREATE INDEX terminal_followups_task ON workspace_terminal_followups(task, id);
CREATE TABLE workspace_terminal_followup_receivers (
    followup TEXT NOT NULL REFERENCES workspace_terminal_followups(id),
    session TEXT NOT NULL,
    acknowledged_digest TEXT,
    PRIMARY KEY(followup, session)
) STRICT;
CREATE INDEX terminal_followup_receivers_session ON workspace_terminal_followup_receivers(session, followup);
-- Last fenced invocation, including those with no intervening human input.
CREATE TABLE workspace_terminal_followup_heads (
    task TEXT PRIMARY KEY,
    provider_session TEXT NOT NULL,
    tool_id TEXT NOT NULL
) STRICT;
-- Exhaustion cannot silently admit a report while later source is untracked.
CREATE TABLE workspace_terminal_followup_overflow (
    provider_session TEXT PRIMARY KEY,
    generation INTEGER NOT NULL CHECK(generation > 0)
) STRICT;
CREATE TABLE workspace_terminal_followup_overflow_ack (
    task TEXT NOT NULL,
    session TEXT NOT NULL,
    provider_session TEXT NOT NULL,
    generation INTEGER NOT NULL,
    PRIMARY KEY(task, session, provider_session)
) STRICT;
PRAGMA user_version = 26;
