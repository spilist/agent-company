-- The few bind and revoke requests, copied once per entry: joined inline, the planner walks every earlier request for every comment.
CREATE TEMP TABLE IF NOT EXISTS main_binds(sequence INTEGER, session TEXT, commission TEXT);
CREATE TEMP TABLE IF NOT EXISTS main_revokes(sequence INTEGER, commission TEXT);
DELETE FROM main_binds;
DELETE FROM main_revokes;
INSERT INTO main_binds SELECT sequence, json_extract(request,'$.command.session'), json_extract(request,'$.command.commission') FROM workspace_requests WHERE json_extract(request,'$.command.operation')='bind';
INSERT INTO main_revokes SELECT sequence, json_extract(request,'$.command.commission') FROM workspace_requests WHERE json_extract(request,'$.command.operation')='revoke_commission';
