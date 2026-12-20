-- The rest of the history, for readers of returns and acknowledgements. Run it
-- after main_history.sql, whose fill empties main_events. Keep the expression
-- identical to the operation index installed by store::initialize.
INSERT INTO main_events
SELECT sequence, json_extract(request,'$.command.operation'),
       COALESCE(json_extract(request,'$.command.session'),json_extract(request,'$.actor')),
       json_extract(request,'$.command.thread'),json_extract(request,'$.command.generation'),
       json_extract(request,'$.command.comment'),json_extract(request,'$.command.digest')
FROM workspace_requests
WHERE json_extract(request,'$.command.operation') IN ('return_thread','acknowledge');
