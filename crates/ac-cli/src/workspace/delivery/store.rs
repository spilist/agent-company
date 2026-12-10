use super::{
    generated::{self, Receiver},
    hook, overlord, render,
    types::*,
    unread::Unread,
};
use crate::{
    journal, storage,
    workspace::{Result, amendments, images, store, threads},
};
use rusqlite::{Connection, params};
use std::{fs, path::Path, time::Duration};

const ENGINE: &str = "COALESCE((SELECT json_extract(s.document,'$.engine') FROM workspace_sessions s WHERE s.id=c.actor),'')";
const HELD: &str =
    "(SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2)";
const LATEST: &str = "(SELECT json_array(m.sequence,m.body,m.digest,m.recorded_at) FROM workspace_amendments m WHERE m.comment=c.id ORDER BY m.sequence DESC LIMIT 1)";
const UNREAD: &str = "FROM workspace_comments c WHERE thread=?1 AND (actor!=?2 OR EXISTS(SELECT 1 FROM workspace_returns x JOIN workspace_commissions main ON main.role='main' AND main.revoked_at IS NULL AND main.session=?2 WHERE x.thread=c.thread AND c.sequence<=x.through_sequence AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=x.session),(SELECT COALESCE(MAX(sequence),0) FROM workspace_amendments m WHERE m.comment=c.id)))) AND selected(COALESCE((SELECT session=?2 FROM workspace_threads WHERE id=c.thread),0), EXISTS(SELECT 1 FROM workspace_answers a JOIN workspace_questions q ON q.id=a.question JOIN workspace_commissions m ON m.role='main' AND m.revoked_at IS NULL AND m.session=?2 WHERE a.id=c.id AND EXISTS(SELECT 1 FROM workspace_requests b JOIN workspace_commissions former ON former.id=json_extract(b.request,'$.command.commission') AND former.role='main' WHERE json_extract(b.request,'$.command.operation')='bind' AND json_extract(b.request,'$.command.session')=json_extract(q.document,'$.actor') AND b.sequence=(SELECT MAX(b2.sequence) FROM workspace_requests b2 WHERE json_extract(b2.request,'$.command.operation')='bind' AND json_extract(b2.request,'$.command.commission')=former.id AND b2.sequence<(SELECT sequence FROM workspace_requests WHERE key=q.id)) AND NOT EXISTS(SELECT 1 FROM workspace_requests revoked WHERE json_extract(revoked.request,'$.command.operation')='revoke_commission' AND json_extract(revoked.request,'$.command.commission')=former.id AND revoked.sequence<(SELECT sequence FROM workspace_requests WHERE key=q.id)))), EXISTS(SELECT 1 FROM workspace_returns x JOIN workspace_commissions main ON main.role='main' AND main.revoked_at IS NULL AND main.session=?2 WHERE x.thread=c.thread AND c.sequence<=x.through_sequence AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=x.session),(SELECT COALESCE(MAX(sequence),0) FROM workspace_amendments m WHERE m.comment=c.id)))) AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2),(SELECT COALESCE(MAX(sequence),0) FROM workspace_amendments m WHERE m.comment=c.id))";
const WATCHED: &str = "FROM workspace_deliveries d WHERE seen_at IS NULL AND json_extract(document,'$.hook') IS NULL AND rowid=(SELECT MAX(rowid) FROM workspace_deliveries WHERE session=d.session)";
const NOW: &str = "SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')";

struct Waiting {
    hold: u64,
    oldest: String,
    direct: bool,
}

/// Gives the unread selection its rule: SQLite asks the translated `outstanding` for each message.
fn rules(db: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    let held = |n: Option<i64>| n.and_then(|n| u64::try_from(n).ok());
    db.create_scalar_function("selected", 3, FunctionFlags::SQLITE_DETERMINISTIC, |c| {
        Ok(generated::recipient_eligible(
            c.get::<bool>(0)?,
            c.get::<bool>(1)?,
            c.get::<bool>(2)?,
        ))
    })?;
    db.create_scalar_function(
        "outstanding",
        2,
        FunctionFlags::SQLITE_DETERMINISTIC,
        move |c| {
            let latest = u64::try_from(c.get::<i64>(1)?).unwrap_or(0);
            Ok(generated::outstanding(held(c.get(0)?), latest))
        },
    )?;
    Ok(())
}

impl Waiting {
    fn read(db: &Connection, thread: &str, session: &str) -> Result<Self> {
        let oldest: Option<String> = db.query_row(
            &format!("SELECT MIN(recorded_at) {UNREAD}"),
            params![thread, session],
            |r| r.get(0),
        )?;
        let direct = db
            .prepare(&format!("SELECT DISTINCT {ENGINE} {UNREAD}"))?
            .query_map(params![thread, session], |r| r.get::<_, String>(0))?
            .any(|engine| engine.is_ok_and(|engine| !generated::automated(&engine)));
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

pub(super) fn spoken(db: &Connection, thread: &str, session: &str, limited: bool) -> Result<bool> {
    rules(db)?;
    let mut actors = db.prepare(&format!("SELECT DISTINCT actor {UNREAD}"))?;
    let mut actors = actors.query_map(params![thread, session], |r| r.get::<_, String>(0))?;
    Ok(actors
        .any(|actor| actor.is_ok_and(|actor| generated::hooked(actor == "commander", limited))))
}

pub(super) fn pending(db: &Connection, session: Option<&str>) -> Result<Vec<Pending>> {
    rules(db)?;
    let mut pending = vec![];
    let main = super::super::lifecycle::main_session(db)?;
    for thread in threads::all(db, None)? {
        let mut recipients = Vec::new();
        if let Some(assigned) = thread.session.as_deref() {
            recipients.push(assigned);
        }
        if let Some(main) = main.as_deref()
            && !recipients.contains(&main)
        {
            recipients.push(main);
        }
        for session in recipients
            .into_iter()
            .filter(|recipient| session.is_none_or(|s| s == *recipient))
        {
            let count: i64 = db.query_row(
                &format!("SELECT COUNT(*) {UNREAD}"),
                params![thread.id, session],
                |r| r.get(0),
            )?;
            if count > 0 {
                pending.push(Pending {
                    due_at: Waiting::read(db, &thread.id, session)?.due_at(db)?,
                    thread: thread.id.clone(),
                    session: session.to_owned(),
                    count: usize::try_from(count)?,
                });
            }
        }
    }
    Ok(pending)
}

pub(super) fn unseen(db: &Connection, session: &str) -> Result<Vec<u64>> {
    db
        .prepare("SELECT CAST((julianday('now')-julianday(sent_at))*86400 AS INTEGER) FROM workspace_deliveries WHERE seen_at IS NULL AND session=?1 UNION ALL SELECT CAST((julianday('now')-julianday(sent_at))*86400 AS INTEGER) FROM workspace_nudges WHERE session=?1")?
        .query_map([session], |r| r.get::<_, Option<i64>>(0))?
        .map(|age| Ok(u64::try_from(age?.unwrap_or(0).max(0))?))
        .collect::<Result<_>>()
}

pub fn project(db: &Connection, session: Option<&str>) -> Result<Projection> {
    let attempts = db
        .prepare("SELECT document,sent_at,seen_at,problem FROM workspace_deliveries WHERE ?1 IS NULL OR session=?1 ORDER BY rowid")?
        .query_map([session], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .map(|row| {
            let (document, sent_at, seen_at, problem) = row?;
            Ok(Attempt {
                delivery: serde_json::from_str(&document)?,
                sent_at,
                seen_at,
                problem,
            })
        })
        .collect::<Result<_>>()?;
    let mut receivers: Vec<Observation> = journal::store::query(
        db,
        "SELECT document FROM workspace_receivers WHERE ?1 IS NULL OR session=?1 ORDER BY session",
        [session],
    )?;
    for seen in &mut receivers {
        seen.label = generated::receiver_label(seen.receiver);
    }
    Ok(Projection {
        attempts,
        receivers,
        pending: pending(db, session)?,
    })
}

pub(super) fn identity() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("Generate delivery identity: {e}"))?;
    Ok(format!(
        "delivery-{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

pub(super) fn claim(
    db: &mut Connection,
    root: &Path,
    (id, provider): (&str, &str),
    known: Receiver,
    limit: Option<u64>,
) -> Result<Option<(String, String)>> {
    let tx = journal::store::begin(db)?;
    let session = store::load_session(&tx, id)?;
    let at: String = tx.query_row(NOW, [], |r| r.get(0))?;
    let mut due = vec![];
    for pending in pending(&tx, Some(&session.id))? {
        let waiting = Waiting::read(&tx, &pending.thread, &session.id)?;
        let owed = match limit {
            Some(_) => spoken(&tx, &pending.thread, &session.id, true)?,
            None => generated::sendable(known, waiting.due(&tx, &at)?),
        };
        if owed {
            due.push((
                waiting.hold > 0 && !waiting.direct,
                waiting.oldest,
                pending.thread,
            ));
        }
    }
    due.sort();
    let (first, flying) = (due.into_iter().next(), unseen(&tx, id)?);
    let flying = generated::occupied(&flying);
    let granted = generated::granted(&session.provider_session, provider, first.is_some(), flying);
    let (true, Some((_, _, thread))) = (granted, first) else {
        return Ok(None);
    };
    let mut rows = tx
        .prepare(&format!("SELECT id,digest,actor,recorded_at,{ENGINE},source,body,sequence,{HELD},{LATEST} {UNREAD} ORDER BY sequence"))?
        .query_map(params![thread, session.id], Unread::read)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.retain(|row| {
        limit.is_none() || generated::hooked(row.actor == "commander", limit.is_some())
    });
    rows.truncate(usize::try_from(generated::most())?);
    let (generation, kind, earlier): (i64, String, i64) = tx.query_row(
        "SELECT generation,json_extract(target,'$.kind'),(SELECT COUNT(*) FROM workspace_comments WHERE thread=?1 AND sequence<?2) FROM workspace_threads WHERE id=?1",
        params![thread, rows[0].sequence],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let id = identity()?;
    let reserve = limit.map_or(0, generated::reserve);
    let mut heading = render::heading(&id, &kind, &thread, earlier);
    if limit.is_some() {
        let fact = "The commander posted this on the workspace page at";
        heading.insert_str(0, &format!("{fact} {}, delivery {id}\n", rows[0].at));
    }
    let reply = format!("\nReply on the page: ac workspace reply {thread} 'TEXT'\n");
    let mut blocks = vec![];
    for row in &rows {
        blocks.push(render::block(
            heading.len() + usize::try_from(reserve)? + reply.len(),
            &render::Entry {
                id: &row.id,
                actor: &row.actor,
                at: &row.at,
                automated: generated::automated(&row.engine),
                images: images::from_source(&row.source)?.len(),
                body: &row.body,
                corrected: row.corrected.as_deref(),
            },
        ));
    }
    let (count, mut text) = render::text(heading, &blocks, reserve + reply.len() as u64);
    text.push_str(&reply);
    if count == 0 {
        return Ok(None);
    }
    let delivery = Delivery {
        id: id.clone(),
        session: session.id.clone(),
        provider_session: session.provider_session.clone(),
        thread: thread.clone(),
        generation: u64::try_from(generation)?,
        hook: limit.is_some(),
        messages: rows[..count]
            .iter()
            .map(|row| Message {
                id: row.id.clone(),
                digest: row.digest.clone(),
                corrects: row.corrects,
            })
            .collect(),
    };
    tx.execute("INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at) VALUES (?1,?2,?3,?4,?5,?6)",params![id,thread,session.id,generation,serde_json::to_string(&delivery)?,at])?;
    for (message, row) in delivery.messages.iter().zip(&rows) {
        tx.execute(
            "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET amendment=excluded.amendment",
            params![session.id, message.id, at, i64::try_from(row.version)?],
        )?;
    }
    tx.commit()?;
    fs::File::open(root)?.sync_all()?;
    Ok(Some((id, text)))
}

/// The number of the text `session` is recorded as holding of a message, if any.
pub fn held(db: &Connection, session: &str, comment: &str) -> Result<Option<u64>> {
    use rusqlite::OptionalExtension;
    let held: Option<i64> = db
        .query_row(
            "SELECT amendment FROM workspace_acknowledgements WHERE session=?1 AND comment=?2",
            params![session, comment],
            |r| r.get(0),
        )
        .optional()?;
    Ok(held.map(u64::try_from).transpose()?)
}

fn undo(db: &mut Connection, session: &str, id: &str) -> Result<()> {
    let tx = db.transaction()?;
    let refused: Delivery = journal::store::load(
        &tx,
        "SELECT document FROM workspace_deliveries WHERE id=?1",
        id,
    )?;
    for message in &refused.messages {
        let gave = amendments::version(&tx, &message.id, &message.digest)?;
        let now = held(&tx, session, &message.id)?;
        match generated::restored(now, gave, message.corrects) {
            Some(holds) => tx.execute(
                "UPDATE workspace_acknowledgements SET amendment=?3 WHERE session=?1 AND comment=?2",
                params![session, message.id, i64::try_from(holds)?],
            )?,
            None => tx.execute(
                "DELETE FROM workspace_acknowledgements WHERE session=?1 AND comment=?2",
                params![session, message.id],
            )?,
        };
    }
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
        label: String::new(),
        detail,
        observed_at: db.query_row(NOW, [], |r| r.get(0))?,
    };
    db.execute("INSERT INTO workspace_receivers(session,document) VALUES (?1,?2) ON CONFLICT(session) DO UPDATE SET document=excluded.document",params![session,serde_json::to_string(&observation)?])?;
    Ok(())
}

fn runs(provider: &str, pane: &overlord::Pane) -> bool {
    pane.session_id
        .as_deref()
        .is_some_and(|id| generated::runs(provider, id))
}

fn observe(db: &Connection, panes: &[overlord::Pane]) -> Result<()> {
    let open: Vec<Delivery> = journal::store::query(db, &format!("SELECT document {WATCHED}"), [])?;
    for delivery in open {
        if panes.iter().any(|pane| {
            let named = pane.latest_request.as_deref().unwrap_or_default();
            generated::seen(
                runs(&delivery.provider_session, pane),
                pane.state_approx,
                named.contains(&delivery.id),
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

pub fn tick(root: &Path, base: Option<&str>, endpoint: &str) -> Result<Option<Duration>> {
    let path = root.join("journal.sqlite3");
    let (owed, marked);
    let mut waiting: Vec<String> = {
        let db = storage::read_database(&path)?;
        (owed, marked) = hook::mark(&db, root, endpoint)?;
        let waiting: Vec<String> = pending(&db, None)?.into_iter().map(|p| p.session).collect();
        let watched: bool =
            db.query_row(&format!("SELECT EXISTS(SELECT 1 {WATCHED})"), [], |r| {
                r.get(0)
            })?;
        let main = super::super::lifecycle::main_session(&db)?;
        let nudging = match main {
            Some(main) => super::super::owed::all(&db)?
                .iter()
                .any(|o| o.session == main),
            None => false,
        };
        if waiting.is_empty() && !watched && !nudging {
            return Ok(Some(Duration::MAX));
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
            (&session, owed.contains(&session).then_some(marked)),
        ) {
            eprintln!("Agent Company could not deliver input to {session}: {error}");
        }
    }
    if let (Some(base), Some(Ok(panes))) = (base, &observed) {
        super::nudge::tick(&mut db, base, panes)?;
    }
    Ok(None)
}

fn serve(
    db: &mut Connection,
    root: &Path,
    base: Option<&str>,
    answer: Option<&[overlord::Pane]>,
    problem: &str,
    (session, channel): (&str, Option<bool>),
) -> Result<()> {
    let session = store::load_session(db, session)?;
    let matching: Vec<&overlord::Pane> = answer
        .unwrap_or_default()
        .iter()
        .filter(|pane| runs(&session.provider_session, pane))
        .collect();
    let facts: Vec<generated::Pane> = matching
        .iter()
        .map(|p| generated::Pane {
            idle: generated::is_idle(&p.state),
            approximate: p.state_approx,
            asked: p.pending_questions > 0,
        })
        .collect();
    let flying = generated::occupied(&unseen(db, &session.id)?);
    let known = generated::receiver(base.is_some(), answer.is_some(), flying, &facts);
    let mut detail = match known {
        Receiver::Unanswered => problem.to_owned(),
        Receiver::Busy => matching[0].state.clone(),
        _ => String::new(),
    };
    let own = (&session.id[..], &session.provider_session[..]);
    if let (Some(base), [pane], true) = (base, &matching[..], generated::sendable(known, true))
        && let Some((id, text)) = claim(db, root, own, known, None)?
    {
        match overlord::keys(
            base,
            &pane.pane,
            Some(&session.provider_session),
            &id,
            &text,
        ) {
            Ok(None) => {}
            Ok(Some(refusal)) => {
                undo(db, &session.id, &id)?;
                detail = refusal;
            }
            Err(error) => {
                db.execute(
                    "UPDATE workspace_deliveries SET problem=?2 WHERE id=?1",
                    params![id, error.to_string()],
                )?;
            }
        }
    }
    let proven = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_deliveries WHERE session=?1 AND json_extract(document,'$.hook'))", [&session.id], |r| r.get(0))?;
    let off = generated::channel_note(channel.is_some(), channel == Some(true), proven);
    let said = [detail, off].into_iter().filter(|part| !part.is_empty());
    note(db, &session.id, known, said.collect::<Vec<_>>().join(" · "))
}

#[cfg(test)]
mod tests;
