use super::{Connection, Result, generated, main_history, ws_generated};

pub(super) const UNREAD: &str = r#"
FROM delivery_posts c
WHERE thread=?1 AND not_own(c.actor,?2)
AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2),c.latest)
AND selected(
    COALESCE(c.receiver=?2,0),
    EXISTS(SELECT 1 FROM workspace_answers a JOIN workspace_questions q ON q.id=a.question
        JOIN workspace_commissions m ON m.role='main' AND m.revoked_at IS NULL AND m.session=?2
        WHERE a.id=c.id AND EXISTS(
            SELECT 1 FROM main_binds b JOIN workspace_requests r ON r.key=q.id
            WHERE b.session=json_extract(q.document,'$.actor') AND b.sequence<r.sequence AND r.sequence<b.until)),
    EXISTS(SELECT 1 FROM workspace_returns x
        JOIN workspace_commissions main ON main.role='main' AND main.revoked_at IS NULL AND main.session=?2
        WHERE x.thread=c.thread AND c.sequence<=x.through_sequence
        AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=x.session),c.latest)),
    worker_authored(session_actor(c.actor,EXISTS(SELECT 1 FROM workspace_sessions WHERE id=c.actor)), c.main_author,
        COALESCE((SELECT json_extract(s.document,'$.engine') FROM workspace_sessions s WHERE s.id=c.actor),'')),
    notice_pending(COALESCE(json_extract(c.source,'$.kind'),'message'),
        EXISTS(SELECT 1 FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL AND session=?2),
        EXISTS(SELECT 1 FROM workspace_acknowledgements a JOIN workspace_commissions m ON m.session=a.session
            AND m.role='main' WHERE a.comment=c.id)),
    COALESCE(json_extract(c.source,'$.kind'),'message'))
AND incoming(c.route_role IS 'main' AND c.receiver IS ?2,c.main_author,
    EXISTS(SELECT 1 FROM prior_main p WHERE p.comment=c.id AND p.digest=c.latest_digest))
"#;

/// Gives the unread selection its rule: SQLite asks the translated rules for each message.
pub(super) fn rules(db: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    #[rustfmt::skip] db.create_scalar_function("incoming",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::incoming(c.get(0)?,c.get(1)?,c.get(2)?)))?;
    let held = |n: Option<i64>| n.and_then(|n| u64::try_from(n).ok());
    #[rustfmt::skip] db.create_scalar_function("session_actor",2,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(ws_generated::session_actor(&c.get::<String>(0)?,c.get::<bool>(1)?)))?;
    #[rustfmt::skip] db.create_scalar_function("worker_authored",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::worker_authored(c.get::<bool>(0)?,c.get::<bool>(1)?,&c.get::<String>(2)?)))?;
    #[rustfmt::skip] db.create_scalar_function("notice_pending",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::notice_pending(&c.get::<String>(0)?,c.get::<bool>(1)?,c.get::<bool>(2)?)))?;
    #[rustfmt::skip] db.create_scalar_function("selected",6,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::selected_for(c.get::<bool>(0)?,c.get::<bool>(1)?,c.get::<bool>(2)?,c.get::<bool>(3)?,c.get::<bool>(4)?,&c.get::<String>(5)?)))?;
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
