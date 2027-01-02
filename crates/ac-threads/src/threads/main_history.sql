-- Only successful operations are in workspace_requests. The operation index
-- and workspace_main_history, both installed by store::initialize, serve these filters;
-- keep their expressions identical.
CREATE TEMP TABLE IF NOT EXISTS main_events(
    sequence INTEGER PRIMARY KEY, operation TEXT, session TEXT, thread TEXT,
    generation INTEGER, comment TEXT, digest TEXT
);
CREATE INDEX IF NOT EXISTS temp.main_returns ON main_events(thread,operation,generation);
DELETE FROM main_events;
INSERT INTO main_events
SELECT sequence, json_extract(request,'$.command.operation'),
       COALESCE(json_extract(request,'$.command.session'),json_extract(request,'$.actor')),
       json_extract(request,'$.command.thread'),json_extract(request,'$.command.generation'),
       json_extract(request,'$.command.comment'),json_extract(request,'$.command.digest')
FROM workspace_requests
WHERE json_extract(request,'$.command.operation') IN ('bind','revoke_commission')
UNION ALL
SELECT sequence, json_extract(request,'$.command.operation'),
       COALESCE(json_extract(request,'$.command.session'),json_extract(request,'$.actor')),
       json_extract(request,'$.command.thread'),json_extract(request,'$.command.generation'),
       json_extract(request,'$.command.comment'),json_extract(request,'$.command.digest')
FROM workspace_requests
WHERE json_extract(request,'$.command.operation') IN ('return_thread','acknowledge') /*reach*/;

-- binds
-- Main is the sole commission role. Both replacement and revocation end a tenure
-- and increment the generation of each conversation following main. This part
-- reads the log itself, never main_events, so a reader that needs only who held
-- main can run from here without disturbing the events another reader loaded.
CREATE TEMP TABLE IF NOT EXISTS main_binds(sequence INTEGER PRIMARY KEY, session TEXT, until INTEGER, moves INTEGER);
CREATE UNIQUE INDEX IF NOT EXISTS temp.main_moves ON main_binds(moves);
DELETE FROM main_binds;
INSERT INTO main_binds
SELECT sequence,session,until,moves FROM (
    SELECT sequence,session,operation,
           LEAD(sequence,1,9223372036854775807) OVER (ORDER BY sequence) AS until,
           ROW_NUMBER() OVER (ORDER BY sequence DESC)-1 AS moves
    FROM (
        SELECT sequence, json_extract(request,'$.command.operation') AS operation,
               COALESCE(json_extract(request,'$.command.session'),json_extract(request,'$.actor')) AS session
        FROM workspace_requests
        WHERE json_extract(request,'$.command.operation') IN ('bind','revoke_commission')
    )
) WHERE operation='bind';

CREATE TEMP VIEW IF NOT EXISTS delivery_posts AS
SELECT c.*, t.session AS receiver, t.route_role, t.generation AS route_generation,
       COALESCE(json_extract(c.source,'$.record.main'),EXISTS(
           SELECT 1 FROM main_binds b JOIN workspace_requests r ON r.key=c.id
           WHERE b.session=c.actor AND b.sequence<r.sequence AND r.sequence<b.until
       )) AS main_author,
       COALESCE(json_extract(c.source,'$.record.stand_in'),0) AS stand_in_author,
       COALESCE(m.sequence,0) AS latest, COALESCE(m.digest,c.digest) AS latest_digest,
       COALESCE(m.body,c.body) AS latest_body, m.recorded_at AS latest_at
FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread
LEFT JOIN workspace_amendments m ON m.sequence=(
    SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id
);

CREATE TEMP VIEW IF NOT EXISTS direct_replies AS
SELECT o.id, o.thread, o.source,
       (o.kind='handed_over' AND json_extract(r.request,'$.command.outcome')='handed_over'
           AND json_type(r.request,'$.command.reply_digest')='text') AS handover,
       COALESCE(json_extract(r.request,'$.command.reply_digest'),s.digest)=s.latest_digest AS current
FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
JOIN delivery_posts s ON s.id=o.source AND s.thread=o.thread
WHERE o.id=o.reference AND o.kind IN ('answered','declined','handed_over')
  AND json_extract(r.request,'$.command.operation')='comment'
  AND json_extract(r.request,'$.command.in_reply_to')=o.source;
