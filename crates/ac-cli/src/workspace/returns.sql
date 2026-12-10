CREATE TABLE workspace_returns (
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    session TEXT NOT NULL REFERENCES workspace_sessions(id),
    through_sequence INTEGER NOT NULL,
    PRIMARY KEY(thread, session, through_sequence)
) STRICT;
-- Recover only the recorded worker lifecycle's own ended, scoped grants. A later assignment to
-- the same session is a new decision and must not be overwritten by this one-time recovery.
INSERT OR IGNORE INTO workspace_returns(thread,session,through_sequence)
SELECT t.id,t.session,COALESCE((SELECT MAX(sequence) FROM workspace_comments WHERE thread=t.id),0)
FROM workspace_threads t JOIN workspace_grants g ON g.session=t.session
WHERE recover_worker_route(
    g.id=t.session || '-grant',
    COALESCE(json_extract(g.document,'$.scope.key')=t.target_key,0),
    COALESCE(g.revoked_at IS NOT NULL AND g.revocation_reason='The worker session ended',0),
    NOT EXISTS (SELECT 1 FROM workspace_requests ended
      WHERE json_extract(ended.request,'$.command.operation')='revoke'
        AND json_extract(ended.request,'$.command.grant')=g.id
        AND NOT EXISTS (SELECT 1 FROM workspace_requests later
            WHERE later.sequence > ended.sequence
              AND json_extract(later.request,'$.command.operation')='assign'
              AND json_extract(later.request,'$.command.thread')=t.id)));
UPDATE workspace_threads SET
    session=(SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL),
    route_role='main', generation=generation+1
WHERE EXISTS (SELECT 1 FROM workspace_returns r WHERE r.thread=workspace_threads.id AND r.session=workspace_threads.session);
PRAGMA user_version = 16;
