use super::{
    generated::{self, Receiver},
    hook, overlord, render,
    types::*,
};
use crate::{
    journal, storage,
    workspace::{Result, images, store, threads},
};
use rusqlite::{Connection, params};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

const ENGINE: &str = "COALESCE((SELECT json_extract(s.document,'$.engine') FROM workspace_sessions s WHERE s.id=c.actor),'')";
const UNREAD: &str = "FROM workspace_comments c WHERE thread=?1 AND actor!=?2 AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2)";
const WATCHED: &str = "FROM workspace_deliveries d WHERE seen_at IS NULL AND json_extract(document,'$.hook') IS NULL AND rowid=(SELECT MAX(rowid) FROM workspace_deliveries WHERE session=d.session)";
const NOW: &str = "SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')";

struct Waiting {
    hold: u64,
    oldest: String,
    direct: bool,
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
    let mut actors = db.prepare(&format!("SELECT DISTINCT actor {UNREAD}"))?;
    let mut actors = actors.query_map(params![thread, session], |r| r.get::<_, String>(0))?;
    Ok(actors
        .any(|actor| actor.is_ok_and(|actor| generated::hooked(actor == "commander", limited))))
}

pub(super) fn pending(db: &Connection, session: Option<&str>) -> Result<Vec<Pending>> {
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

fn unseen(db: &Connection, session: &str) -> Result<Vec<u64>> {
    db
        .prepare("SELECT CAST((julianday('now')-julianday(sent_at))*86400 AS INTEGER) FROM workspace_deliveries WHERE seen_at IS NULL AND session=?1")?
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

fn identity() -> Result<String> {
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
        .prepare(&format!("SELECT id,digest,actor,recorded_at,{ENGINE},source,body,sequence {UNREAD} ORDER BY sequence"))?
        .query_map(params![thread, session.id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, String>(6)?, r.get::<_, i64>(7)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.retain(|row| limit.is_none() || generated::hooked(row.2 == "commander", limit.is_some()));
    rows.truncate(usize::try_from(generated::most())?);
    let (generation, kind, earlier): (i64, String, i64) = tx.query_row(
        "SELECT generation,json_extract(target,'$.kind'),(SELECT COUNT(*) FROM workspace_comments WHERE thread=?1 AND sequence<?2) FROM workspace_threads WHERE id=?1",
        params![thread, rows[0].7],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let id = identity()?;
    let reserve = limit.map_or(0, generated::reserve);
    let mut heading = render::heading(&id, &kind, &thread, earlier);
    if limit.is_some() {
        let fact = "The commander posted this on the workspace page at";
        heading.insert_str(0, &format!("{fact} {}, delivery {id}\n", rows[0].3));
    }
    let mut blocks = vec![];
    for (id, _, actor, at, engine, source, body, _) in &rows {
        blocks.push(render::block(
            heading.len() + usize::try_from(reserve)?,
            &render::Entry {
                id,
                actor,
                at,
                automated: generated::automated(engine),
                images: images::from_source(source)?.len(),
                body,
            },
        ));
    }
    let (count, text) = render::text(heading, &blocks, reserve);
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
                id: row.0.clone(),
                digest: row.1.clone(),
            })
            .collect(),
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
    Ok(Some((id, text)))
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

pub type Panes = Vec<(String, String, bool)>;

#[derive(Default)]
pub struct Watch {
    asked: Mutex<Option<Instant>>,
    seen: Mutex<Panes>,
}

impl Watch {
    pub fn panes(&self) -> Panes {
        *self.asked.lock().unwrap() = Some(Instant::now());
        self.seen.lock().unwrap().clone()
    }
    pub fn observe(&self, base: &str) {
        let asked = *self.asked.lock().unwrap();
        let panes = if asked.is_some_and(|at| generated::watched(at.elapsed().as_secs())) {
            overlord::sessions(base)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|pane| Some((pane.session_id?, pane.pane, pane.state_approx)))
                .collect()
        } else {
            vec![]
        };
        *self.seen.lock().unwrap() = panes;
    }
}

fn shown<'a>(panes: &'a Panes, provider: &str) -> Option<&'a str> {
    let matching: Vec<_> = panes
        .iter()
        .filter(|(session, ..)| generated::runs(provider, session))
        .collect();
    let facts: Vec<generated::Pane> = matching
        .iter()
        .map(|(_, _, approximate)| generated::Pane {
            idle: false,
            approximate: *approximate,
            asked: false,
        })
        .collect();
    generated::receiver_certain(generated::receiver(true, true, false, &facts))
        .then(|| matching[0].1.as_str())
}

pub fn chosen(root: &Path, panes: &Panes) -> Result<BTreeMap<String, String>> {
    if panes.is_empty() {
        return Ok(BTreeMap::new());
    }
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let routes = db
        .prepare("SELECT t.id,json_extract(s.document,'$.provider_session') FROM workspace_threads t JOIN workspace_sessions s ON s.id=t.session")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(routes
        .into_iter()
        .filter_map(|(thread, provider)| Some((thread, shown(panes, &provider)?.to_owned())))
        .collect())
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
        if waiting.is_empty() && !watched {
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
