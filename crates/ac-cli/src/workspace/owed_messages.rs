pub const MESSAGES: &str = "WITH commanders AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,c.latest,
                   c.thread,t.session,t.route_role IS 'main' AS follows,t.rowid AS position,
                   max(r.sequence) OVER (PARTITION BY c.thread) AS newest
            FROM workspace_threads t CROSS JOIN delivery_posts c ON c.thread=t.id
            LEFT JOIN workspace_amendments a ON a.sequence=c.latest
            JOIN workspace_requests r ON r.key=COALESCE(a.id,c.id)
            JOIN workspace_requests original ON original.key=c.id
            WHERE ?3 AND c.actor='commander' AND (?1 IS NULL OR t.session=?1)
                AND (?4 OR NOT (c.thread GLOB 'terminal-thread-*' AND c.id GLOB 'terminal-*'))
        ), peers AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,c.latest,
                   c.thread,t.session,t.route_role IS 'main' AS follows,t.rowid AS position,
                   NULL AS newest
            FROM delivery_posts c JOIN workspace_threads t ON t.id=c.thread
            LEFT JOIN workspace_amendments a ON a.sequence=c.latest
            JOIN workspace_requests r ON r.key=COALESCE(a.id,c.id)
            JOIN workspace_requests original ON original.key=c.id
            WHERE ?2 AND (c.id IN (
                SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.request_reply')=1
            ) OR (
                -- A quote or goal proposal a session relayed before reply requests existed
                -- is owed too, while its thread still routes to main.
                c.id GLOB 'mcp-*' AND t.route_role IS 'main' AND t.session IS NOT NULL
                AND EXISTS(SELECT 1 FROM workspace_sessions s WHERE s.id=c.actor)
                AND json_extract(original.request,'$.command.operation')='comment'
                AND json_extract(original.request,'$.command.request_reply') IS NULL
                AND (SELECT substr(w.body,1,instr(w.body||char(10),char(10))-1) FROM workspace_comments w WHERE w.id=c.id)
                    IN ('Unverified user quote relayed by a session','Session goal proposal')
            ))
        ), inputs AS (SELECT * FROM commanders UNION ALL SELECT * FROM peers)
        SELECT i.sequence,i.actor,i.id,i.latest_digest,coalesce(a.body,c.body),coalesce(a.recorded_at,c.recorded_at),
               i.thread,i.session,i.follows
        FROM inputs i CROSS JOIN workspace_comments c ON c.id=i.id
        LEFT JOIN workspace_amendments a ON a.sequence=i.latest
        WHERE i.actor!='commander' OR i.sequence=i.newest
        ORDER BY i.position,i.sequence";
