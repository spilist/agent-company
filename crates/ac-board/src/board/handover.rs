use super::{Result, main_history};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
pub struct Handover {
    pub id: String,
    pub thread: String,
    pub body: String,
    pub digest: String,
    pub recorded_at: String,
    pub origin: &'static str,
}

pub(super) fn project(
    db: &Connection,
    viewer: Option<&str>,
    main: Option<&str>,
) -> Result<Vec<Handover>> {
    let Some(main) = main.filter(|main| viewer == Some(*main)) else {
        return Ok(Vec::new());
    };
    main_history::ensure_binds(db)?;
    let Some((from, session)) = db
        .query_row(
            "SELECT sequence,session FROM main_binds ORDER BY sequence DESC LIMIT 1 OFFSET 1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
    else {
        return Ok(Vec::new());
    };
    let (until, current): (i64, String) = db.query_row(
        "SELECT sequence,session FROM main_binds ORDER BY sequence DESC LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if current != main {
        return Ok(Vec::new());
    }
    let mut stmt = db.prepare(
        "SELECT c.id,c.thread,COALESCE(a.body,c.body),COALESCE(a.digest,c.digest),COALESCE(a.recorded_at,c.recorded_at),
                json_extract(c.source,'$.record.main_route'),w.sequence,c.sequence
         FROM workspace_comments c
         JOIN workspace_requests w ON w.key=c.id AND w.sequence>?1 AND w.sequence<?2
         LEFT JOIN workspace_amendments a ON a.sequence=(SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id)
         WHERE c.actor=?3 AND COALESCE(json_extract(c.source,'$.kind'),'message')='handover'
           AND json_extract(c.source,'$.record.main')=1
           AND length(trim(COALESCE(a.body,c.body)))>0
         ORDER BY c.sequence",
    )?;
    let rows = stmt.query_map(params![from, until, session], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Option<i64>>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    let mut marked = Vec::new();
    for row in rows {
        let (
            id,
            thread,
            body,
            digest,
            recorded_at,
            recorded_route,
            request_sequence,
            comment_sequence,
        ) = row?;
        if recorded_route == Some(0) {
            continue;
        }
        if recorded_route.is_none()
            && !legacy_main_route(db, &thread, comment_sequence, request_sequence)?
        {
            continue;
        }
        marked.push(Handover {
            id,
            thread,
            body,
            digest,
            recorded_at,
            origin: "marked",
        });
    }
    if !marked.is_empty() {
        return Ok(marked);
    }
    let mut stmt = db.prepare(
        "SELECT c.id,c.thread,COALESCE(a.body,c.body),COALESCE(a.digest,c.digest),COALESCE(a.recorded_at,c.recorded_at),
                json_extract(c.source,'$.record.main_route'),w.sequence,c.sequence
         FROM workspace_comments c
         JOIN workspace_requests w ON w.key=c.id AND w.sequence>?1 AND w.sequence<?2
         LEFT JOIN workspace_amendments a ON a.sequence=(SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id)
         WHERE c.actor=?3 AND COALESCE(json_extract(c.source,'$.kind'),'message')='message'
           AND json_extract(c.source,'$.record.main')=1
           AND json_extract(w.request,'$.command.operation')='comment'
           AND c.id NOT GLOB 'terminal-*' AND c.report IS NULL
           AND json_extract(w.request,'$.command.in_reply_to') IS NULL
           AND json_extract(w.request,'$.command.outcome') IS NULL
           AND json_extract(w.request,'$.command.handover') IS NULL
           AND coalesce(json_extract(w.request,'$.command.request_reply'),0)=0
           AND coalesce(json_extract(w.request,'$.command.opinion_only'),0)=0
           AND json_extract(w.request,'$.command.reply_digest') IS NULL
           AND json_extract(w.request,'$.command.reason') IS NULL
           AND length(trim(COALESCE(a.body,c.body)))>0
         ORDER BY c.sequence DESC",
    )?;
    let rows = stmt.query_map(params![from, until, session], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Option<i64>>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    for row in rows {
        let (
            id,
            thread,
            body,
            digest,
            recorded_at,
            recorded_route,
            request_sequence,
            comment_sequence,
        ) = row?;
        if recorded_route == Some(0) {
            continue;
        }
        if recorded_route.is_none()
            && !legacy_main_route(db, &thread, comment_sequence, request_sequence)?
        {
            continue;
        }
        return Ok(vec![Handover {
            id,
            thread,
            body,
            digest,
            recorded_at,
            origin: "last",
        }]);
    }
    Ok(Vec::new())
}

fn legacy_main_route(
    db: &Connection,
    thread: &str,
    comment_sequence: i64,
    before: i64,
) -> Result<bool> {
    let target_kind: Option<String> = db
        .query_row(
            "SELECT json_extract(target,'$.kind') FROM workspace_threads WHERE id=?1",
            [thread],
            |r| r.get(0),
        )
        .optional()?;
    let creation: Option<(i64, String)> = db
        .query_row(
            "SELECT sequence,request FROM workspace_requests
             WHERE (json_extract(request,'$.command.operation')='open' AND 'ws-'||key||'-task'=?1)
                OR (json_extract(request,'$.command.operation')='work' AND 'ws-'||key=?1)
                OR (json_extract(request,'$.command.operation')='discuss' AND 'ws-'||key||'-thread'=?1)
             ORDER BY sequence LIMIT 1",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (from, mut main) = match creation {
        Some((sequence, encoded)) => {
            let value: Value = serde_json::from_str(&encoded)?;
            let command = &value["command"];
            let discuss_session = command["operation"] == "discuss"
                && command["target"]["kind"].as_str() == Some("session");
            (sequence, command["session"].is_null() && !discuss_session)
        }
        None => (0, true),
    };
    let mut stmt = db.prepare(
        "SELECT sequence,key,request FROM workspace_requests
         WHERE sequence>?1 AND sequence<?2 AND (
             (json_extract(request,'$.command.operation') IN ('assign','return_thread')
                AND json_extract(request,'$.command.thread')=?3)
             OR (json_extract(request,'$.command.operation')='take'
                AND json_extract(request,'$.command.task')=?3)
         ) ORDER BY sequence",
    )?;
    let events = stmt
        .query_map(params![from, before, thread], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let returned: Vec<(String, i64)> = db
        .prepare(
            "SELECT session,through_sequence FROM workspace_returns
             WHERE thread=?1 AND through_sequence<?2 ORDER BY through_sequence DESC",
        )?
        .query_map(params![thread, comment_sequence], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut recovered = None;
    for (session, through) in returned {
        if !return_row_matched(db, thread, before, &session, through)? {
            recovered = Some((session, through));
            break;
        }
    }
    let ended = match &recovered {
        Some((session, _)) => db
            .query_row(
                "SELECT MAX(w.sequence) FROM workspace_requests w
                 JOIN workspace_threads t ON t.id=?3
                 JOIN workspace_grants g ON g.id=?1 || '-grant' AND g.session=?1
                 WHERE w.sequence<?2
                   AND json_extract(g.document,'$.scope.key')=t.target_key
                   AND json_extract(w.request,'$.command.operation')='revoke'
                   AND json_extract(w.request,'$.command.grant')=g.id
                   AND json_extract(w.request,'$.command.reason')='The worker session ended'",
                params![session, before, thread],
                |r| r.get::<_, Option<i64>>(0),
            )
            .optional()?
            .flatten(),
        None => None,
    };
    let mut applied_recovery = false;
    for (sequence, key, encoded) in events {
        if let Some(at) = ended
            && !applied_recovery
            && sequence > at
        {
            main = true;
            applied_recovery = true;
        }
        let value: Value = serde_json::from_str(&encoded)?;
        match value["command"]["operation"].as_str() {
            Some("return_thread") => main = true,
            Some("assign") => {
                main = value["command"]["resume_report"].is_string()
                    && value["command"]["session"].is_null()
                    && target_kind.as_deref() != Some("session");
            }
            Some("take") if main => {
                let actor = value["actor"].as_str().unwrap_or("");
                let current: Option<String> = db
                    .query_row(
                        "SELECT session FROM main_binds WHERE sequence<?1 AND ?1<until ORDER BY sequence DESC LIMIT 1",
                        [sequence],
                        |r| r.get(0),
                    )
                    .optional()?;
                main = current.as_deref() == Some(actor)
                    && !task_was_waiting(db, thread, &key, sequence)?;
            }
            _ => (),
        }
    }
    if ended.is_some() {
        if !applied_recovery {
            main = true;
        }
    } else if let Some((_, through)) = recovered {
        let anchor: i64 = db.query_row(
            "SELECT COALESCE(MAX(w.sequence),0) FROM workspace_comments c
             JOIN workspace_requests w ON w.key=c.id
             WHERE c.thread=?1 AND c.sequence<=?2",
            params![thread, through],
            |r| r.get(0),
        )?;
        if !route_request_between(db, thread, anchor, before)? {
            main = true;
        } else if !route_request_after(db, thread, before)? {
            main = db
                .query_row(
                    "SELECT route_role IS 'main' FROM workspace_threads WHERE id=?1",
                    [thread],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(false);
        }
    }
    Ok(main)
}

fn route_request_between(db: &Connection, thread: &str, after: i64, before: i64) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE sequence>?2 AND sequence<?3 AND (
             (json_extract(request,'$.command.operation') IN ('assign','return_thread')
                AND json_extract(request,'$.command.thread')=?1)
             OR (json_extract(request,'$.command.operation')='take'
                AND json_extract(request,'$.command.task')=?1)))",
        params![thread, after, before],
        |r| r.get(0),
    )?)
}

fn route_request_after(db: &Connection, thread: &str, after: i64) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE sequence>?2 AND (
             (json_extract(request,'$.command.operation') IN ('assign','return_thread')
                AND json_extract(request,'$.command.thread')=?1)
             OR (json_extract(request,'$.command.operation')='take'
                AND json_extract(request,'$.command.task')=?1)))",
        params![thread, after],
        |r| r.get(0),
    )?)
}

fn return_row_matched(
    db: &Connection,
    thread: &str,
    before: i64,
    session: &str,
    through: i64,
) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(
           SELECT 1 FROM workspace_requests r
           WHERE json_extract(r.request,'$.command.operation')='return_thread'
             AND json_extract(r.request,'$.command.thread')=?1
             AND json_extract(r.request,'$.command.session')=?2
             AND r.sequence<?3
             AND ?4 = (
               SELECT COALESCE(MAX(c.sequence),0) FROM workspace_comments c
               WHERE c.thread=?1 AND c.recorded_at<=json_extract(r.receipt,'$.recorded_at')
                 AND NOT EXISTS(SELECT 1 FROM workspace_requests w
                     WHERE w.key=c.id AND w.sequence>r.sequence)
                 AND (c.id NOT GLOB 'auto-close-*'
                      OR c.recorded_at<json_extract(r.receipt,'$.recorded_at')
                      OR c.sequence<=?4)
             )
         )",
        params![thread, session, before, through],
        |r| r.get(0),
    )?)
}

fn task_was_waiting(db: &Connection, task: &str, take_key: &str, before: i64) -> Result<bool> {
    let mission: Option<String> = db
        .query_row("SELECT mission FROM tasks WHERE id=?1", [task], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(phase) = db
        .query_row(
            "SELECT CASE
                 WHEN prev.object=cur.object THEN json_extract(prev.receipt,'$.state.phase')
                 ELSE 'ready' END
             FROM journal cur
             JOIN journal prev ON prev.sequence<cur.sequence AND (
                 (prev.object=cur.object AND json_type(prev.receipt,'$.state.phase') IS NOT NULL)
                 OR (prev.object=?3
                     AND json_extract(prev.request,'$.command.operation')='revise_mission')
             )
             WHERE cur.key='ws-' || ?1
               AND cur.object=?2
             ORDER BY prev.sequence DESC LIMIT 1",
            params![take_key, task, mission],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten()
    {
        return Ok(phase == "waiting");
    }
    let last: Option<String> = db
        .query_row(
            "SELECT CASE
                 WHEN json_type(receipt,'$.result.state.phase') IS NOT NULL
                   THEN json_extract(receipt,'$.result.state.phase')
                 WHEN json_extract(request,'$.command.operation')='assign' THEN 'ready'
                 WHEN json_extract(request,'$.command.operation')='interpret' THEN 'ready'
                 ELSE NULL END
             FROM workspace_requests
             WHERE sequence<?2 AND (
                 (json_type(receipt,'$.result.state.phase') IS NOT NULL
                    AND json_extract(request,'$.command.task')=?1)
                 OR (json_extract(request,'$.command.operation')='assign'
                    AND json_extract(request,'$.command.thread')=?1)
                 OR (json_extract(request,'$.command.operation')='interpret'
                    AND json_extract(request,'$.command.mission')=?3)
                 OR (json_extract(request,'$.command.operation')='open'
                    AND 'ws-'||key||'-task'=?1)
                 OR (json_extract(request,'$.command.operation')='work'
                    AND 'ws-'||key=?1)
             ) ORDER BY sequence DESC LIMIT 1",
            params![task, before, mission],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    Ok(last.as_deref() == Some("waiting"))
}
