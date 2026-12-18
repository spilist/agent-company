use super::{Connection, Result, generated};
use rusqlite::functions::FunctionFlags;

// Read attempts on every pending scan: a refusal can delete an attempt without
// appending a workspace request. The collection orders by `received`, which the
// selection rules register before every call.
pub(super) fn refresh(db: &Connection) -> Result<()> {
    db.create_scalar_function("same_route", 4, FunctionFlags::SQLITE_DETERMINISTIC, |c| {
        let mut args = [0_u64; 4];
        for (i, value) in args.iter_mut().enumerate() {
            let Ok(number) = u64::try_from(c.get::<i64>(i)?) else {
                return Ok(false);
            };
            *value = number;
        }
        let [attempt, current, moves, through] = args;
        Ok(generated::same_route(attempt, current, moves, through))
    })?;
    #[rustfmt::skip] db.create_scalar_function("as_main",5,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::as_main(c.get(0)?,c.get(1)?,c.get(2)?,c.get(3)?,c.get(4)?)))?;
    db.create_scalar_function(
        "prior_evidence",
        7,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |c| {
            Ok(generated::prior_evidence(
                c.get(0)?,
                c.get(1)?,
                c.get(2)?,
                c.get(3)?,
                c.get(4)?,
                c.get(5)?,
                c.get(6)?,
            ))
        },
    )?;
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS prior_main(
        comment TEXT PRIMARY KEY, digest TEXT NOT NULL, session TEXT NOT NULL,
        evidence TEXT NOT NULL, attempt TEXT
    ) WITHOUT ROWID;
    DELETE FROM prior_main;",
    )?;
    db.execute(COLLECT, [])?;
    Ok(())
}

/// The request log's last sequence, read in the claim's transaction: where the claim stands
/// among binds and revocations.
pub(super) fn position(db: &Connection) -> Result<u64> {
    let last = "SELECT COALESCE(MAX(sequence),0) FROM workspace_requests";
    Ok(u64::try_from(
        db.query_row(last, [], |r| r.get::<_, i64>(0))?,
    )?)
}

// One pass over the attempts of former mains, messages opened last: a claim that recorded
// the log position and was seen or handed to a hook is placed in the tenure holding it. An
// unobserved send proves nothing beyond its route, so a return still sends its text again. An earlier attempt keeps its route's
// tenure, or off a main route the session's last one, where only the conversation's
// unchanged assignment is evidence. The last row kept for a message is its latest receipt,
// so a later send that is no receipt there cannot hide an earlier one.
pub(super) const COLLECT: &str = r#"
WITH sources AS MATERIALIZED (
    SELECT e.comment,e.digest,e.thread,e.session,e.sequence,
           NULL AS attempt,1 AS hand,0 AS identity,0 AS continuous,0 AS observed,0 AS hook
    FROM main_events e JOIN main_binds b
      ON b.session=e.session AND b.sequence<e.sequence AND e.sequence<b.until
    WHERE e.operation='acknowledge'
    UNION ALL
    SELECT json_extract(msg.value,'$.id'),json_extract(msg.value,'$.digest'),
           d.thread,d.session,b.sequence,d.id,0,
           d.id IS json_extract(d.document,'$.id')
             AND d.session IS json_extract(d.document,'$.session')
             AND d.thread IS json_extract(d.document,'$.thread')
             AND d.generation IS json_extract(d.document,'$.generation')
             AND json_extract(s.document,'$.provider_session')=json_extract(d.document,'$.provider_session'),
           as_main(d.log IS NOT NULL,COALESCE(d.log<b.until,0),t.route_role IS 'main',
             t.session IS NOT d.session AND same_route(d.generation,t.generation,b.moves,COALESCE(
                (SELECT MAX(generation) FROM main_events WHERE thread=d.thread AND operation='return_thread'),
                CASE WHEN EXISTS(SELECT 1 FROM workspace_returns x WHERE x.thread=d.thread)
                    THEN t.generation ELSE 0 END)),
             t.session IS NOT d.session AND t.generation=d.generation),
           d.seen_at IS NOT NULL,COALESCE(json_extract(d.document,'$.hook'),0)
    FROM (SELECT *,CASE WHEN seen_at IS NOT NULL OR json_extract(document,'$.hook')
            THEN json_extract(document,'$.log') END AS log FROM workspace_deliveries) d
    CROSS JOIN workspace_threads t ON t.id=d.thread
    CROSS JOIN workspace_sessions s ON s.id=d.session AND s.id IS NOT (
        SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL)
    CROSS JOIN main_binds b ON b.sequence=CASE
        WHEN d.log IS NOT NULL THEN (SELECT MAX(sequence) FROM main_binds WHERE session=d.session AND sequence<=d.log)
        WHEN t.route_role IS 'main' THEN (SELECT sequence FROM main_binds WHERE session=d.session AND moves=t.generation-d.generation)
        ELSE (SELECT MAX(sequence) FROM main_binds WHERE session=d.session) END
    CROSS JOIN json_each(d.document,'$.messages') msg
), evidence AS MATERIALIZED (
    SELECT c.id,c.latest_digest,h.session,h.attempt,h.sequence,c.route_role,
           prior_evidence(a.amendment=c.latest AND COALESCE(h.digest=c.latest_digest,0),
                 h.hand,h.attempt IS NOT NULL,COALESCE(h.identity,0),
                 h.continuous,h.observed,h.hook) AS kind
    FROM sources h JOIN delivery_posts c ON c.id=h.comment AND c.thread=h.thread
    JOIN workspace_acknowledgements a ON a.comment=c.id AND a.session=h.session
    WHERE CASE WHEN c.route_role IS 'main' THEN h.session<>c.receiver
        ELSE EXISTS(SELECT 1 FROM workspace_answers w WHERE w.id=c.id) AND h.session IS NOT (
            SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL) END
)
INSERT OR REPLACE INTO prior_main(comment,digest,session,evidence,attempt)
SELECT id,latest_digest,session,kind,attempt FROM evidence WHERE kind<>''
ORDER BY received(route_role IS 'main',kind),sequence
"#;
