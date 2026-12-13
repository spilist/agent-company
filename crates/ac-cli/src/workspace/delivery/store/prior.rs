use super::{Connection, Result, generated};
use rusqlite::functions::FunctionFlags;

// Read attempts once per pending scan, independently of the request-log cache.
// A refusal can delete an attempt without appending a workspace request.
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
           same_route(d.generation,t.generation,b.moves,COALESCE(
                (SELECT MAX(generation) FROM main_events WHERE thread=d.thread AND operation='return_thread'),
                CASE WHEN EXISTS(SELECT 1 FROM workspace_returns x WHERE x.thread=d.thread)
                    THEN t.generation ELSE 0 END)),
           d.seen_at IS NOT NULL,COALESCE(json_extract(d.document,'$.hook'),0)
    FROM workspace_deliveries d
    JOIN workspace_threads t ON t.id=d.thread AND t.route_role='main' AND t.session<>d.session
    JOIN workspace_sessions s ON s.id=d.session
    JOIN main_binds b ON b.session=d.session AND b.moves=t.generation-d.generation
    CROSS JOIN json_each(d.document,'$.messages') msg
), evidence AS MATERIALIZED (
    SELECT c.id,c.latest_digest,h.session,h.attempt,h.sequence,
           prior_evidence(a.amendment=c.latest AND COALESCE(h.digest=c.latest_digest,0),
                 h.hand,h.attempt IS NOT NULL,COALESCE(h.identity,0),
                 h.continuous,h.observed,h.hook) AS kind
    FROM sources h JOIN delivery_posts c ON c.id=h.comment AND c.thread=h.thread
    JOIN workspace_acknowledgements a ON a.comment=c.id AND a.session=h.session
    WHERE c.route_role='main' AND h.session<>c.receiver
)
INSERT OR REPLACE INTO prior_main(comment,digest,session,evidence,attempt)
SELECT id,latest_digest,session,kind,attempt FROM evidence WHERE kind<>'' ORDER BY sequence
"#;
