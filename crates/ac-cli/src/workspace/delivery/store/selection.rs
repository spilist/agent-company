use super::{
    Connection, Pending, Result, generated, main_history, pending_for, threads, ws_generated,
};

// Only the board displays due_at. Claim reads the hold and age in its own transaction.
pub(in crate::workspace::delivery) fn pending(
    db: &Connection,
    session: Option<&str>,
) -> Result<Vec<Pending>> {
    let routes = threads::read(db, |_, _| Ok(()))?;
    pending_for(db, session, &routes, false, false, |_, _| Ok(None))
}

pub(in crate::workspace::delivery) fn marker_rows(
    db: &Connection,
    scope: &super::super::Mark,
) -> Result<Vec<Pending>> {
    if matches!(scope, super::super::Mark::Dispatch) {
        return pending(db, None);
    }
    // Refresh writes the main marker unconditionally. Only commander input can
    // require a worker marker (refresh_preserves_the_hook).
    let routes = threads::read(db, |_, _| Ok(()))?;
    pending_for(db, None, &routes, true, false, |_, _| Ok(None))
}

// An answer to a question that a session asked while it was bound main, for the current main.
macro_rules! main_answer {
    () => {
        r#"EXISTS(SELECT 1 FROM workspace_answers a JOIN workspace_questions q ON q.id=a.question
        JOIN workspace_commissions m ON m.role='main' AND m.revoked_at IS NULL AND m.session=?2
        WHERE a.id=c.id AND EXISTS(
            SELECT 1 FROM main_binds b JOIN workspace_requests r ON r.key=q.id
            WHERE b.session=json_extract(q.document,'$.actor') AND b.sequence<r.sequence AND r.sequence<b.until))"#
    };
}

// A provisional send counts for delivery, never for a worker read.
// SQLite asks the terms in this order. Who may receive a message rejects nearly every old row from
// its own columns, so it comes before the retirements, which parse requests and task documents.
macro_rules! selected {
    ($missing:literal, $current:literal) => {
        concat!(r#"
FROM delivery_posts c
WHERE thread=?1 AND not_own(c.actor,?2)
AND "#, $missing, r#"
AND selected(
    COALESCE(c.receiver=?2,0),
    "#, main_answer!(), r#",
    EXISTS(SELECT 1 FROM workspace_returns x
        JOIN workspace_commissions main ON main.role='main' AND main.revoked_at IS NULL AND main.session=?2
        WHERE x.thread=c.thread AND c.sequence<=x.through_sequence
        AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=x.session),c.latest)),
    worker_authored(session_actor(c.actor,EXISTS(SELECT 1 FROM workspace_sessions WHERE id=c.actor)), c.main_author,
        COALESCE((SELECT json_extract(s.document,'$.engine') FROM workspace_sessions s WHERE s.id=c.actor),'')),
    EXISTS(SELECT 1 FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL AND session=?2),
    notice_kind(COALESCE(json_extract(c.source,'$.kind'),'message'))
        AND EXISTS(SELECT 1 FROM workspace_acknowledgements a JOIN workspace_commissions m ON m.session=a.session
        AND m.role='main' WHERE a.comment=c.id),
    COALESCE(json_extract(c.source,'$.kind'),'message'))
AND incoming(main_route(c.route_role IS 'main' AND c.receiver IS ?2,COALESCE(c.receiver=?2,0),"#, main_answer!(), r#"),
    c.main_author,EXISTS(SELECT 1 FROM prior_main p WHERE p.comment=c.id AND p.digest=c.latest_digest
        AND received(c.route_role IS 'main',p.evidence)))
AND (COALESCE(json_extract(c.source,'$.kind'),'message') <> 'issue_comment'
    OR EXISTS(SELECT 1 FROM workspace_issue_watches w
        WHERE w.question=json_extract(c.source,'$.record.issue_comment.question')
          AND w.stopped_at IS NULL))
"#, $current)
    };
}

// Reverse the verdict key for an indexed lookup, then verify the complete key,
// task and workspace timestamp. A later take can reuse an older post.
// A report notice's id is its report request key: probe that unique key first, then
// the task row. Reverse the assessment key to check the last bind before the
// verdict. Its upper bound also excludes judgments during a vacancy.
pub(super) const UNREAD: &str = selected!(
    r#"outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2),c.latest)"#,
    r#"AND (c.actor<>'controller' OR c.id NOT GLOB 'review-needed-*' OR c.latest<>0 OR NOT EXISTS(
    SELECT 1 FROM main_reviews r WHERE r.thread=c.thread AND r.sequence>c.sequence
    AND answered_review(c.body,c.thread,r.report,
        (SELECT max(sequence) FROM main_reviews WHERE thread=c.thread AND report=r.report AND sequence<c.sequence),
        r.body,NOT EXISTS(SELECT 1 FROM workspace_amendments WHERE comment=r.id))))
AND (c.actor<>'controller' OR c.id NOT GLOB 'install-needed-*' OR EXISTS(SELECT 1 FROM live_installs i WHERE i.id=c.id))
AND (c.actor<>'controller' OR c.id NOT GLOB 'promise-due-*' OR EXISTS(
    SELECT 1 FROM workspace_comments src JOIN workspace_promises p ON p.id=src.id
    WHERE src.thread=c.thread AND src.sequence=CAST(substr(c.id,1+length('promise-due-')) AS INTEGER)
    AND p.resolution IS NULL AND p.outcome_kind IS NULL
    AND EXISTS(SELECT 1 FROM workspace_commissions m WHERE m.role='main' AND m.revoked_at IS NULL AND m.session=?2)))
AND (c.id NOT GLOB 'worker-idle-*' OR c.latest<>0 OR json_extract(c.source,'$.kind') IS NOT 'wait_notice'
    OR NOT EXISTS(SELECT 1 FROM workspace_requests r WHERE r.key=c.id
        AND json_extract(r.request,'$.command.worker_idle.stage')='alert')
    OR EXISTS(SELECT 1 FROM live_premortems p WHERE p.id=c.id))
AND (c.actor<>'controller' OR c.id NOT GLOB 'premortem-*' OR EXISTS(SELECT 1 FROM live_premortems p WHERE p.id=c.id))
AND (c.actor<>'controller' OR c.id NOT GLOB 'assess-due-*' OR EXISTS(SELECT 1 FROM live_assessments a WHERE a.id=c.id))
AND NOT retire_notice(c.latest<>0,
    EXISTS(SELECT 1 FROM workspace_requests r WHERE r.key=c.id AND json_extract(r.request,'$.command.request_reply')=1),
    EXISTS(SELECT 1 FROM ended_posts e WHERE e.id=c.id),
    CASE WHEN c.actor='controller' THEN (
        SELECT t.document -> '$.state.phase' FROM workspace_requests r JOIN tasks t ON t.id=c.thread
        WHERE r.key=substr(c.id,1+length('ws-'),length(c.id)-length('ws-')-length('-verdict'))
          AND c.id='ws-'||r.key||'-verdict'
          AND json_extract(r.request,'$.command.operation')='take'
          AND json_extract(r.request,'$.command.task')=c.thread
          AND json_extract(r.receipt,'$.recorded_at')=c.recorded_at
          AND json_extract(r.receipt,'$.result.verdict.verdict')='reject'
    ) END,
    CASE WHEN json_extract(c.source,'$.kind') IN ('report_notice','wait_notice') THEN EXISTS(
        SELECT 1 FROM workspace_requests r CROSS JOIN tasks t
        -- Only the final assessment can establish current acceptance. Reports keep their history.
        CROSS JOIN json_each(CASE json_extract(c.source,'$.kind')
          WHEN 'wait_notice' THEN jsonb_array(jsonb_extract(t.document,'$.assessments[#-1]'))
          ELSE jsonb_extract(t.document,'$.assessments') END) j
        CROSS JOIN workspace_requests judge CROSS JOIN main_binds b
        WHERE r.key=c.id AND t.id=c.thread
        AND json_extract(r.request,'$.command.task')=c.thread AND json_extract(r.request,'$.actor')=c.actor
        AND CASE json_extract(c.source,'$.kind')
          WHEN 'report_notice' THEN json_extract(r.request,'$.command.operation')='report'
            AND json_extract(j.value,'$.report')='ws-'||c.id
          WHEN 'wait_notice' THEN json_extract(r.request,'$.command.operation')='wait'
            AND json_extract(r.request,'$.command.worker_limit') IS NULL
            AND json_extract(j.value,'$.report')=json_extract(t.document,'$.latest_report')
            AND json_extract(j.value,'$.report')=json_extract(t.document,'$.reports[#-1].id')
            AND settled_wait(json_type(r.request,'$.command.uncertain') IS 'false',
              json_extract(r.request,'$.command.commit') IS NULL OR
                json_extract(r.request,'$.command.commit') IS json_extract(t.document,'$.reports[#-1].commit'),
              json_extract(t.document,'$.state.phase') IS 'accepted',
              json_extract(j.value,'$.verdict') IS 'accept')
        END
        AND (json_extract(c.source,'$.kind')='report_notice' OR judge.sequence>r.sequence)
        AND judge.key=substr(json_extract(j.value,'$.id'),1+length('ws-'))
        AND json_extract(j.value,'$.id')='ws-'||judge.key
        AND json_extract(judge.request,'$.command.operation')='assess'
        AND json_extract(judge.request,'$.command.task')=c.thread
        AND json_extract(judge.request,'$.command.report')=json_extract(j.value,'$.report')
        AND json_extract(judge.request,'$.actor')=json_extract(j.value,'$.consumer')
        AND b.sequence=(SELECT MAX(sequence) FROM main_binds WHERE sequence<judge.sequence)
        AND judge.sequence<b.until AND b.session=json_extract(j.value,'$.consumer')
    ) ELSE 0 END)"#
);

const UNCONFIRMED: &str = selected!(
    "NOT EXISTS(SELECT 1 FROM main_events e
    WHERE e.operation='acknowledge' AND e.session=?2 AND e.thread=c.thread
    AND e.comment=c.id AND e.digest=c.latest_digest)",
    ""
);

/// Check in the report transaction so an intervening post or edit forces another read.
pub(in crate::workspace) fn check_report(
    db: &Connection,
    task: &str,
    session: &str,
    sortie: &str,
) -> Result<()> {
    let engine = super::store::load_session(db, session)?.engine;
    // Only the request log orders takes, posts and edits together. Neither the
    // per-table sequences nor timestamps can distinguish all three events.
    let taken = u64::try_from(db.query_row(
        "SELECT sequence FROM workspace_requests WHERE key=?1",
        [sortie.strip_prefix("ws-").unwrap_or(sortie)],
        |r| r.get::<_, i64>(0),
    )?)?;
    rules(db)?;
    super::prior::refresh(db)?;
    let mut missing = db.prepare(&format!(
        "SELECT c.id,c.actor,c.main_author,COALESCE((
            SELECT sequence FROM workspace_requests WHERE key=COALESCE(
                (SELECT id FROM workspace_amendments WHERE sequence=c.latest),c.id)
        ),0) {UNCONFIRMED} ORDER BY c.sequence"
    ))?;
    let mut assigned = db.prepare(
        "SELECT id FROM workspace_threads WHERE session=?1
        AND json_extract(target,'$.kind')='task' AND json_extract(target,'$.id')=?2 ORDER BY rowid",
    )?;
    let mut unread = Vec::new();
    for thread in assigned.query_map([session, task], |r| r.get::<_, String>(0))? {
        let thread = thread?;
        let mut rows = missing.query([thread.as_str(), session])?;
        while let Some(row) = rows.next()? {
            let actor: String = row.get(1)?;
            let written = u64::try_from(row.get::<_, i64>(3)?)?;
            if generated::needs_read_receipt(&engine, &actor, row.get(2)?, taken, written) {
                unread.push(format!("{} on {thread}", row.get::<_, String>(0)?));
            }
        }
    }
    if !unread.is_empty() {
        return Err(format!(
            "Before reporting, read {} in one fresh ac workspace show ENDPOINT KEY. \
             Apply corrections and recheck affected work. As {session}, use ac workspace apply \
             ENDPOINT KEY FILE for each acknowledge request with a fresh key, thread, comment id \
             and digest (amended.digest or source.snapshot) from that reading, then retry the report.",
            unread.join(", ")
        ).into());
    }
    Ok(())
}

/// Gives the unread selection its rule: SQLite asks the translated rules for each message.
pub(super) fn rules(db: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    #[rustfmt::skip] db.create_scalar_function("received",2,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::received(c.get(0)?,&c.get::<String>(1)?)))?;
    #[rustfmt::skip] db.create_scalar_function("main_route",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::main_route(c.get(0)?,c.get(1)?,c.get(2)?)))?;
    #[rustfmt::skip] db.create_scalar_function("incoming",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::incoming(c.get(0)?,c.get(1)?,c.get(2)?)))?;
    db.execute_batch(
        "CREATE TEMP VIEW IF NOT EXISTS main_reviews AS
         SELECT sequence,id,thread,report,body FROM workspace_comments
         WHERE report IS NOT NULL AND json_extract(source,'$.kind')='landing_review'
         AND json_type(source,'$.record.main')='true'",
    )?;
    db.create_scalar_function(
        "answered_review",
        6,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |c| {
            Ok(crate::workspace::landing::external::answered(
                &c.get::<String>(0)?,
                &c.get::<String>(1)?,
                &c.get::<String>(2)?,
                c.get::<Option<i64>>(3)?.and_then(|v| v.try_into().ok()),
                &c.get::<String>(4)?,
                c.get(5)?,
            ))
        },
    )?;
    // Use the same occurrence key and author as duty accounting. This view stays live
    // even when a clock tick ends an occurrence without appending a request.
    db.execute_batch(&format!(
        "CREATE TEMP VIEW IF NOT EXISTS ended_posts AS SELECT c.id {} WHERE o.ended_at IS NOT NULL",
        crate::workspace::duty::TOLD
    ))?;
    db.create_scalar_function(
        "retire_notice",
        5,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |c| {
            let phase = c.get::<Option<String>>(3)?;
            let finished = phase
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .is_some_and(crate::workspace::board::generated::finished);
            Ok(generated::retire_notice(
                c.get(0)?,
                c.get(1)?,
                c.get(2)?,
                phase.is_some(),
                finished,
                c.get(4)?,
            ))
        },
    )?;
    #[rustfmt::skip] db.create_scalar_function("settled_wait",4,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::settled_wait(c.get(0)?,c.get(1)?,c.get(2)?,c.get(3)?)))?;
    let held = |n: Option<i64>| n.and_then(|n| u64::try_from(n).ok());
    #[rustfmt::skip] db.create_scalar_function("session_actor",2,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(ws_generated::session_actor(&c.get::<String>(0)?,c.get::<bool>(1)?)))?;
    #[rustfmt::skip] db.create_scalar_function("worker_authored",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::worker_authored(c.get::<bool>(0)?,c.get::<bool>(1)?,&c.get::<String>(2)?)))?;
    #[rustfmt::skip] db.create_scalar_function("selected",7,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::selected_for(c.get::<bool>(0)?,c.get::<bool>(1)?,c.get::<bool>(2)?,c.get::<bool>(3)?,c.get::<bool>(4)?,c.get::<bool>(5)?,&c.get::<String>(6)?)))?;
    #[rustfmt::skip] db.create_scalar_function("notice_kind",1,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::notice_kind(&c.get::<String>(0)?)))?;
    #[rustfmt::skip] db.create_scalar_function("not_own",2,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::not_own(&c.get::<String>(0)?,&c.get::<String>(1)?)))?;
    db.create_scalar_function(
        "outstanding",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC,
        move |c| {
            let latest = u64::try_from(c.get::<i64>(1)?).unwrap_or(0);
            Ok(generated::outstanding(held(c.get(0)?), latest))
        },
    )?;
    main_history::ensure(db)
}

#[cfg(test)]
pub(in crate::workspace) fn selected_ids(
    db: &Connection,
    thread: &str,
    session: &str,
) -> Vec<String> {
    super::pending(db, Some(session)).unwrap();
    db.prepare(&format!("SELECT c.id {UNREAD} ORDER BY c.sequence"))
        .unwrap()
        .query_map([thread, session], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// Run the production unread selection for one thread and receiver after the
/// stored main history and prior receipts are refreshed, without the caller's
/// full pending scan. Used only by the generated receipt-fact correspondence.
#[cfg(test)]
pub(in crate::workspace) fn receipt_fact_selected_ids(
    db: &Connection,
    thread: &str,
    session: &str,
) -> Result<Vec<String>> {
    rules(db)?;
    super::prior::refresh(db)?;
    let mut rows = db.prepare(&format!("SELECT c.id {UNREAD} ORDER BY c.sequence"))?;
    let selected = rows
        .query_map([thread, session], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(selected)
}
