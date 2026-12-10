CREATE TABLE IF NOT EXISTS workspace_linked_corrections (
  task TEXT NOT NULL REFERENCES tasks(id),
  thread TEXT NOT NULL REFERENCES workspace_threads(id),
  comment TEXT NOT NULL REFERENCES workspace_comments(id),
  session TEXT NOT NULL REFERENCES workspace_sessions(id),
  amendment INTEGER NOT NULL,
  PRIMARY KEY(task,comment,session)
) STRICT;
PRAGMA user_version = 23;
