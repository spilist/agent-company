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
       COALESCE(m.sequence,0) AS latest, COALESCE(m.digest,c.digest) AS latest_digest,
       COALESCE(m.body,c.body) AS latest_body, m.recorded_at AS latest_at
FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread
LEFT JOIN workspace_amendments m ON m.sequence=(
    SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id
);
