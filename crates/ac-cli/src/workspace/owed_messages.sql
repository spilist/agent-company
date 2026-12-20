-- The messages a session may owe a reply to: ?1 is the session, or NULL for every
-- session, and ?2 admits the peer requests, which always go to main. Keep every
-- join from a message to its comment a seek: the plan test in command_test refuses a scan.
WITH commanders AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,c.latest,
                   c.thread,t.session,t.route_role IS 'main' AS follows,t.rowid AS position,
                   max(r.sequence) OVER (PARTITION BY c.thread) AS newest
            FROM workspace_threads t CROSS JOIN delivery_posts c ON c.thread=t.id
            LEFT JOIN workspace_amendments a ON a.sequence=c.latest
            JOIN workspace_requests r ON r.key=COALESCE(a.id,c.id)
            JOIN workspace_requests original ON original.key=c.id
            WHERE c.actor='commander' AND (?1 IS NULL OR t.session=?1)
        ), peers AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,c.latest,
                   c.thread,t.session,t.route_role IS 'main' AS follows,t.rowid AS position,
                   NULL AS newest
            FROM delivery_posts c JOIN workspace_threads t ON t.id=c.thread
            LEFT JOIN workspace_amendments a ON a.sequence=c.latest
            JOIN workspace_requests r ON r.key=COALESCE(a.id,c.id)
            JOIN workspace_requests original ON original.key=c.id
            WHERE ?2 AND c.id IN (
                SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.request_reply')=1
            )
        ), inputs AS (SELECT * FROM commanders UNION ALL SELECT * FROM peers)
        SELECT i.sequence,i.actor,i.id,i.latest_digest,coalesce(a.body,c.body),coalesce(a.recorded_at,c.recorded_at),
               i.thread,i.session,i.follows
        FROM inputs i CROSS JOIN workspace_comments c ON c.id=i.id
        LEFT JOIN workspace_amendments a ON a.sequence=i.latest
        WHERE i.actor!='commander' OR i.sequence=i.newest
        ORDER BY i.position,i.sequence
