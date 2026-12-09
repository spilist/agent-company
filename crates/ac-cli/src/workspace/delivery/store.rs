use super::{
    generated::{self, Receiver},
    mention, overlord, render,
    types::*,
};
use crate::{
    journal, storage,
    workspace::{Result, images, store, threads, types::Session},
};
use rusqlite::{Connection, params};
use std::{fs, path::Path};

const DIRECT: &str = "(c.actor='commander' OR EXISTS(SELECT 1 FROM workspace_sessions s WHERE s.id=c.actor AND json_extract(s.document,'$.engine') IN ('codex','claude')))";
const UNREAD: &str = "FROM workspace_comments c WHERE thread=?1 AND actor!=?2 AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2)";
const NOW: &str = "SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')";

struct Waiting {
    hold: u64,
    oldest: String,
    direct: bool,
}

impl Waiting {
    fn read(db: &Connection, thread: &str, session: &str) -> Result<Self> {
        let (oldest, direct) = db.query_row(
            &format!("SELECT MIN(recorded_at),COALESCE(MAX({DIRECT}),0) {UNREAD}"),
            params![thread, session],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, bool>(1)?)),
        )?;
        Ok(Self {
            hold: threads::held(db, thread)?,
            oldest: oldest.unwrap_or_default(),
            direct,
        })
    }
    fn due(&self, db: &Connection, at: &str) -> Result<bool> {
        if self.hold == 0 || self.direct {
            return Ok(true);
        }
        let age: Option<i64> = db.query_row(
            "SELECT CAST((julianday(?1)-julianday(?2))*86400 AS INTEGER)",
            params![at, self.oldest],
            |r| r.get(0),
        )?;
        Ok(age.is_none_or(|age| {
            generated::due(self.hold, u64::try_from(age.max(0)).unwrap_or(0), false)
        }))
    }
    fn due_at(&self, db: &Connection) -> Result<Option<String>> {
        if self.direct || self.hold == 0 {
            return Ok(None);
        }
        Ok(db.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ',?1,?2)",
            params![self.oldest, format!("+{} seconds", self.hold)],
            |r| r.get(0),
        )?)
    }
}

fn pending(db: &Connection, session: Option<&str>) -> Result<Vec<Pending>> {
    let mut pending = vec![];
    for thread in threads::all(db, session)? {
        let Some(session) = thread.session else {
            continue;
        };
        let count: i64 = db.query_row(
            &format!("SELECT COUNT(*) {UNREAD}"),
            params![thread.id, session],
            |r| r.get(0),
        )?;
        if count > 0 {
            pending.push(Pending {
                due_at: Waiting::read(db, &thread.id, &session)?.due_at(db)?,
                thread: thread.id,
                session,
                count: usize::try_from(count)?,
            });
        }
    }
    Ok(pending)
}

fn unseen(db: &Connection, session: Option<&str>) -> Result<Vec<u64>> {
    db
        .prepare("SELECT CAST((julianday('now')-julianday(sent_at))*86400 AS INTEGER) FROM workspace_deliveries WHERE seen_at IS NULL AND (?1 IS NULL OR session=?1)")?
        .query_map([session], |r| r.get::<_, Option<i64>>(0))?
        .map(|age| Ok(u64::try_from(age?.unwrap_or(0).max(0))?))
        .collect::<Result<_>>()
}

pub fn project(db: &Connection, session: Option<&str>) -> Result<Projection> {
    let attempts = db
        .prepare("SELECT document,sent_at,seen_at FROM workspace_deliveries WHERE ?1 IS NULL OR session=?1 ORDER BY rowid")?
        .query_map([session], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .map(|row| {
            let (document, sent_at, seen_at): (String, String, Option<String>) = row?;
            Ok(Attempt {
                delivery: serde_json::from_str(&document)?,
                sent_at,
                seen_at,
            })
        })
        .collect::<Result<_>>()?;
    Ok(Projection {
        attempts,
        receivers: journal::store::query(
            db,
            "SELECT document FROM workspace_receivers WHERE ?1 IS NULL OR session=?1 ORDER BY session",
            [session],
        )?,
        pending: pending(db, session)?,
    })
}

fn identity() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("Generate delivery identity: {e}"))?;
    Ok(format!(
        "delivery-{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

fn claim(
    db: &mut Connection,
    root: &Path,
    session: &Session,
    known: Receiver,
    pane: &str,
) -> Result<Option<(String, String)>> {
    let tx = journal::store::begin(db)?;
    let at: String = tx.query_row(NOW, [], |r| r.get(0))?;
    let flights = unseen(&tx, Some(&session.id))?;
    let mut due = vec![];
    for pending in pending(&tx, Some(&session.id))? {
        let waiting = Waiting::read(&tx, &pending.thread, &session.id)?;
        if generated::sendable(known, &flights, waiting.due(&tx, &at)?) {
            due.push((
                waiting.hold > 0 && !waiting.direct,
                waiting.oldest,
                pending.thread,
            ));
        }
    }
    due.sort();
    let Some((_, _, thread)) = due.into_iter().next() else {
        return Ok(None);
    };
    let rows = tx
        .prepare(&format!("SELECT id,digest,actor,recorded_at,NOT {DIRECT},source,body,sequence {UNREAD} ORDER BY sequence LIMIT ?3"))?
        .query_map(params![thread, session.id, i64::try_from(generated::most())?], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, bool>(4)?, r.get::<_, String>(5)?, r.get::<_, String>(6)?, r.get::<_, i64>(7)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let (generation, kind, earlier): (i64, String, i64) = tx.query_row(
        "SELECT generation,json_extract(target,'$.kind'),(SELECT COUNT(*) FROM workspace_comments WHERE thread=?1 AND sequence<?2) FROM workspace_threads WHERE id=?1",
        params![thread, rows[0].7],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let id = identity()?;
    let heading = render::heading(&id, &kind, &thread, earlier);
    let mut blocks = vec![];
    for (id, _, actor, at, automated, source, body, _) in &rows {
        blocks.push(render::block(
            heading.len(),
            &render::Entry {
                id,
                actor,
                at,
                automated: *automated,
                images: images::from_source(source)?.len(),
                body,
            },
        ));
    }
    let sizes: Vec<u64> = blocks.iter().map(|b| b.len() as u64).collect();
    let count = usize::try_from(generated::batch(
        generated::budget(heading.len() as u64),
        generated::most(),
        &sizes,
    ))?;
    if count == 0 {
        return Ok(None);
    }
    let delivery = Delivery {
        id: id.clone(),
        session: session.id.clone(),
        provider_session: session.provider_session.clone(),
        thread: thread.clone(),
        generation: u64::try_from(generation)?,
        messages: rows[..count]
            .iter()
            .map(|row| Message {
                id: row.0.clone(),
                digest: row.1.clone(),
            })
            .collect(),
        pane: Some(pane.into()),
        legacy: None,
    };
    tx.execute("INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at) VALUES (?1,?2,?3,?4,?5,?6)",params![id,thread,session.id,generation,serde_json::to_string(&delivery)?,at])?;
    for message in &delivery.messages {
        tx.execute(
            "INSERT INTO workspace_acknowledgements(session,comment,recorded_at) VALUES (?1,?2,?3)",
            params![session.id, message.id, at],
        )?;
    }
    tx.commit()?;
    fs::File::open(root)?.sync_all()?;
    Ok(Some((id, heading + &blocks[..count].concat())))
}

fn undo(db: &mut Connection, session: &str, id: &str) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute("DELETE FROM workspace_acknowledgements WHERE session=?1 AND comment IN (SELECT json_extract(value,'$.id') FROM workspace_deliveries d, json_each(d.document,'$.messages') WHERE d.id=?2)", params![session, id])?;
    tx.execute("DELETE FROM workspace_deliveries WHERE id=?1", [id])?;
    Ok(tx.commit()?)
}

fn note(db: &Connection, session: &str, receiver: Receiver, detail: String) -> Result<()> {
    let previous: Vec<Observation> = journal::store::query(
        db,
        "SELECT document FROM workspace_receivers WHERE session=?1",
        [session],
    )?;
    if previous
        .first()
        .is_some_and(|p| p.receiver == receiver && p.detail == detail)
    {
        return Ok(());
    }
    let observation = Observation {
        session: session.into(),
        receiver,
        label: generated::receiver_label(receiver),
        detail,
        observed_at: db.query_row(NOW, [], |r| r.get(0))?,
    };
    db.execute("INSERT INTO workspace_receivers(session,document) VALUES (?1,?2) ON CONFLICT(session) DO UPDATE SET document=excluded.document",params![session,serde_json::to_string(&observation)?])?;
    Ok(())
}

fn runs(session: &Session, provider: &str, pane: &overlord::Pane) -> bool {
    pane.session_id
        .as_deref()
        .is_some_and(|id| generated::runs(&session.engine, provider, &pane.agent, id))
}

fn observe(db: &Connection, panes: &[overlord::Pane]) -> Result<()> {
    let open: Vec<Delivery> = journal::store::query(
        db,
        "SELECT document FROM workspace_deliveries WHERE seen_at IS NULL",
        [],
    )?;
    for delivery in open {
        let session = store::load_session(db, &delivery.session)?;
        if panes.iter().any(|pane| {
            generated::seen(
                runs(&session, &delivery.provider_session, pane),
                pane.state_approx,
                mention::named(pane.latest_request.as_deref().unwrap_or_default())
                    .contains(&delivery.id),
            )
        }) {
            db.execute(
                &format!("UPDATE workspace_deliveries SET seen_at=({NOW}) WHERE id=?1"),
                [&delivery.id],
            )?;
        }
    }
    Ok(())
}

pub fn tick(root: &Path, base: Option<&str>) -> Result<()> {
    let path = root.join("journal.sqlite3");
    let mut waiting: Vec<String> = {
        let db = storage::read_database(&path)?;
        let waiting: Vec<String> = pending(&db, None)?.into_iter().map(|p| p.session).collect();
        if waiting.is_empty() && !generated::occupied(&unseen(&db, None)?) {
            return Ok(());
        }
        waiting
    };
    waiting.sort();
    waiting.dedup();
    let observed = base.map(overlord::sessions);
    let (panes, problem) = match &observed {
        Some(Ok(panes)) => (&panes[..], String::new()),
        Some(Err(error)) => (&[][..], error.to_string()),
        None => (&[][..], String::new()),
    };
    let mut db = storage::database(&path)?;
    observe(&db, panes)?;
    for session in waiting {
        let answered = matches!(observed, Some(Ok(_)));
        if let Err(error) = serve(
            &mut db,
            root,
            base,
            answered.then_some(panes),
            &problem,
            &session,
        ) {
            eprintln!("Agent Company could not deliver input to {session}: {error}");
        }
    }
    Ok(())
}

fn serve(
    db: &mut Connection,
    root: &Path,
    base: Option<&str>,
    answer: Option<&[overlord::Pane]>,
    problem: &str,
    session: &str,
) -> Result<()> {
    let session = store::load_session(db, session)?;
    let matching: Vec<&overlord::Pane> = answer
        .unwrap_or_default()
        .iter()
        .filter(|pane| runs(&session, &session.provider_session, pane))
        .collect();
    let facts: Vec<generated::Pane> = matching
        .iter()
        .map(|p| generated::Pane {
            idle: generated::is_idle(&p.state),
            approximate: p.state_approx,
            asked: p.pending_questions > 0,
        })
        .collect();
    let known = generated::receiver(base.is_some(), answer.is_some(), &facts);
    let mut detail = match known {
        Receiver::Unanswered => problem.to_owned(),
        Receiver::Busy => matching[0].state.clone(),
        _ => String::new(),
    };
    if let (Some(base), [pane], true) = (base, &matching[..], generated::sendable(known, &[], true))
        && let Some((id, text)) = claim(db, root, &session, known, &pane.pane)?
    {
        match overlord::keys(base, &pane.pane, &session.provider_session, &id, &text) {
            Ok(None) => {}
            Ok(Some(refusal)) => {
                undo(db, &session.id, &id)?;
                detail = refusal;
            }
            Err(error) => {
                eprintln!(
                    "Agent Company delivery {id} has no answer ({error}); it is not sent again"
                )
            }
        }
    }
    note(db, &session.id, known, detail)
}

#[cfg(test)]
mod tests;
