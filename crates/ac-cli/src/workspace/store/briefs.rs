//! What a board reads of finished and unfinished work without its long texts. The triggers write a
//! brief with the row it shortens, whichever program writes it; every service start fills it again.
//! `json()` around every part keeps it from being stored as quoted text.
//! The text of the report a task still stands on stays, because boards quote it.
pub(super) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS workspace_briefs (
    kind TEXT NOT NULL, id TEXT NOT NULL, document TEXT NOT NULL, requirements TEXT,
    PRIMARY KEY (kind, id)
) STRICT, WITHOUT ROWID;
DROP VIEW IF EXISTS workspace_brief_rows;
CREATE VIEW workspace_brief_rows(kind, id, document, requirements) AS
SELECT 'task', t.id, json_set(t.document,
    '$.revisions', json((SELECT json_group_array(json(json_set(value,
        '$.requirements', '', '$.authority', '', '$.reason', ''))) FROM json_each(t.document, '$.revisions'))),
    '$.reports', json((SELECT json_group_array(json(CASE
        WHEN json_extract(value, '$.id') = json_extract(t.document, '$.latest_report')
            AND json_extract(t.document, '$.state.phase') NOT IN ('accepted', 'cancelled') THEN json(value)
        ELSE json_set(value, '$.summary', '', '$.evidence', json('[]')) END)) FROM json_each(t.document, '$.reports'))),
    '$.assessments', json((SELECT json_group_array(json(json_set(value,
        '$.summary', '', '$.evidence', json('[]')))) FROM json_each(t.document, '$.assessments')))),
    json_extract(t.document, '$.revisions[#-1].requirements')
FROM tasks t
UNION ALL
SELECT 'mission', m.id, json_set(m.document,
    '$.revisions', json((SELECT json_group_array(json(json_set(value,
        '$.original', json_set(json_extract(value, '$.original'), '$.content', json('[]'), '$.record', NULL),
        '$.before', json('[]'), '$.after', json('[]')))) FROM json_each(m.document, '$.revisions')))),
    NULL
FROM missions m;
DROP TRIGGER IF EXISTS workspace_brief_task_added;
CREATE TRIGGER workspace_brief_task_added AFTER INSERT ON tasks BEGIN
    INSERT OR REPLACE INTO workspace_briefs SELECT * FROM workspace_brief_rows WHERE kind='task' AND id=new.id;
END;
DROP TRIGGER IF EXISTS workspace_brief_task_changed;
CREATE TRIGGER workspace_brief_task_changed AFTER UPDATE ON tasks BEGIN
    INSERT OR REPLACE INTO workspace_briefs SELECT * FROM workspace_brief_rows WHERE kind='task' AND id=new.id;
END;
DROP TRIGGER IF EXISTS workspace_brief_mission_added;
CREATE TRIGGER workspace_brief_mission_added AFTER INSERT ON missions BEGIN
    INSERT OR REPLACE INTO workspace_briefs SELECT * FROM workspace_brief_rows WHERE kind='mission' AND id=new.id;
END;
DROP TRIGGER IF EXISTS workspace_brief_mission_changed;
CREATE TRIGGER workspace_brief_mission_changed AFTER UPDATE ON missions BEGIN
    INSERT OR REPLACE INTO workspace_briefs SELECT * FROM workspace_brief_rows WHERE kind='mission' AND id=new.id;
END;
DROP TRIGGER IF EXISTS workspace_brief_task_gone;
CREATE TRIGGER workspace_brief_task_gone AFTER DELETE ON tasks BEGIN
    DELETE FROM workspace_briefs WHERE kind='task' AND id=old.id;
END;
DROP TRIGGER IF EXISTS workspace_brief_mission_gone;
CREATE TRIGGER workspace_brief_mission_gone AFTER DELETE ON missions BEGIN
    DELETE FROM workspace_briefs WHERE kind='mission' AND id=old.id;
END;
DELETE FROM workspace_briefs;
INSERT INTO workspace_briefs SELECT * FROM workspace_brief_rows;

DROP INDEX IF EXISTS workspace_comment_routing;
CREATE INDEX IF NOT EXISTS workspace_comment_reading ON workspace_comments(thread, sequence, id, actor,
    json_extract(source, '$.kind'), json_extract(source, '$.record.main'), recorded_at, digest);
CREATE INDEX IF NOT EXISTS workspace_comment_readers ON workspace_acknowledgements(comment, session, amendment);
CREATE INDEX IF NOT EXISTS workspace_thread_proposals ON workspace_proposals(thread, sequence);
CREATE INDEX IF NOT EXISTS workspace_thread_deliveries ON workspace_deliveries(thread);
CREATE INDEX IF NOT EXISTS workspace_question_links ON workspace_questions(sequence, id, thread, supersedes,
    json_extract(document, '$.withdrawal') IS NULL, json_extract(document, '$.affects'));
CREATE INDEX IF NOT EXISTS workspace_interpreted ON workspace_interpretations(json_extract(document, '$.object'));
CREATE INDEX IF NOT EXISTS workspace_outcome_sources ON workspace_message_outcomes(source, kind);
CREATE INDEX IF NOT EXISTS workspace_journal_changes ON journal(object, json_extract(receipt, '$.recorded_at'));
CREATE INDEX IF NOT EXISTS workspace_main_history ON workspace_requests(
    json_extract(request, '$.command.operation'), json_extract(request, '$.command.thread'), sequence,
    json_extract(request, '$.command.session'), json_extract(request, '$.actor'),
    json_extract(request, '$.command.generation'), json_extract(request, '$.command.comment'),
    json_extract(request, '$.command.digest'))
WHERE json_extract(request, '$.command.operation') IN ('return_thread', 'acknowledge');
"#;
