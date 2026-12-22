pub const MESSAGES: &str = "WITH commanders AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,c.latest,
                   c.thread,t.session,t.rowid AS position,
                   original.sequence AS original_sequence,
                   max(original.sequence) OVER (PARTITION BY c.thread) AS newest_original
            FROM workspace_threads t CROSS JOIN delivery_posts c ON c.thread=t.id
            LEFT JOIN workspace_amendments a ON a.sequence=c.latest
            JOIN workspace_requests r ON r.key=COALESCE(a.id,c.id)
            JOIN workspace_requests original ON original.key=c.id
            WHERE c.actor='commander' AND (?1 IS NULL OR t.session=?1)
        ), peers AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,c.latest,
                   c.thread,t.session,t.rowid AS position,
                   NULL AS original_sequence,NULL AS newest_original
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
               i.thread,i.session
        FROM inputs i CROSS JOIN workspace_comments c ON c.id=i.id
        LEFT JOIN workspace_amendments a ON a.sequence=i.latest
        WHERE i.actor!='commander' OR i.original_sequence=i.newest_original OR i.sequence>i.newest_original
        ORDER BY i.position,i.sequence";

/// `{message}` stands for `threads::MESSAGE`. Everything that can open or settle a commander message, from each conversation's last
/// commander message on, in request order. An answer without a digest names the original text,
/// and a promise the text stored with it.
pub const EVENTS: &str = "WITH scope AS MATERIALIZED (
            SELECT c.thread,MAX(c.sequence) AS start,MAX(r.sequence) AS opened,COUNT(*) AS posts
            FROM workspace_threads t CROSS JOIN workspace_comments c ON c.thread=t.id AND c.actor='commander'
            CROSS JOIN workspace_requests r ON r.key=c.id
            WHERE ?1 IS NULL OR t.session=?1 GROUP BY c.thread
        )
        SELECT s.thread,s.posts,r.sequence,CASE WHEN c.actor='commander' THEN 'post' ELSE 'note' END AS kind,
               c.id,c.digest,c.actor,json_extract(c.source,'$.record.receiver') AS receiver,
               json_extract(c.source,'$.record.main') AS main,r.sequence AS written
        FROM scope s CROSS JOIN workspace_comments c ON c.thread=s.thread AND c.sequence>=s.start
        CROSS JOIN workspace_requests r ON r.key=c.id
        WHERE c.actor='commander' OR (
            json_extract(r.request,'$.command.operation') IN ('comment','question')
            AND json_extract(r.request,'$.command.reply_digest') IS NULL
            AND json_extract(r.request,'$.command.request_reply') IS NOT 1
            AND {message}
            AND NOT EXISTS(SELECT 1 FROM workspace_message_outcomes o WHERE o.id=c.id AND o.reference=c.id))
        UNION ALL
        SELECT s.thread,s.posts,r.sequence,'edit',c.id,a.digest,NULL,NULL,NULL,NULL
        FROM scope s CROSS JOIN workspace_comments c ON c.thread=s.thread AND c.actor='commander'
        CROSS JOIN workspace_amendments a ON a.comment=c.id
        CROSS JOIN workspace_requests r ON r.key=a.id AND r.sequence>s.opened
        UNION ALL
        SELECT s.thread,s.posts,r.sequence,o.kind,o.source,
               COALESCE(json_extract(r.request,'$.command.reply_digest'),json_extract(r.request,'$.command.digest'),
                 (SELECT source_digest FROM workspace_promises WHERE id=o.id),
                 (SELECT digest FROM workspace_comments WHERE id=o.source)),
               d.actor,json_extract(d.source,'$.record.receiver'),json_extract(d.source,'$.record.main'),
               (SELECT sequence FROM workspace_requests WHERE key=d.id)
        FROM workspace_message_outcomes o CROSS JOIN scope s ON s.thread=o.thread
        CROSS JOIN workspace_requests r ON r.key=o.id AND r.sequence>s.opened
        LEFT JOIN workspace_comments d ON d.id=o.reference AND d.thread=o.thread
        WHERE o.kind IN ('answered','declined') OR (o.kind='resolved' AND length(trim(o.reason))>0)
        ORDER BY 1,3";

/// The requests that decided who one conversation's messages were for. No session means main.
pub const ROUTES: &str = "SELECT sequence,json_extract(request,'$.command.operation') AS operation,
               COALESCE(json_extract(request,'$.command.session'),
                 CASE WHEN json_extract(request,'$.command.operation')='discuss'
                       AND json_extract(request,'$.command.target.kind')='session'
                      THEN json_extract(request,'$.command.target.id') END)
        FROM workspace_requests
        WHERE key IN (substr(?1,4),substr(?1,4,length(?1)-8),substr(?1,4,length(?1)-10))
          AND ?1=CASE json_extract(request,'$.command.operation')
                 WHEN 'open' THEN 'ws-'||key||'-task' WHEN 'discuss' THEN 'ws-'||key||'-thread'
                 WHEN 'work' THEN 'ws-'||key END
        UNION ALL
        SELECT sequence,json_extract(request,'$.command.operation'),
               CASE json_extract(request,'$.command.operation') WHEN 'take' THEN json_extract(request,'$.actor')
                    WHEN 'assign' THEN json_extract(request,'$.command.session') END
        FROM workspace_requests
        WHERE COALESCE(json_extract(request,'$.command.thread'),json_extract(request,'$.command.task'))=?1
          AND json_extract(request,'$.command.operation') IN ('assign','return_thread','take')
        ORDER BY 1";
