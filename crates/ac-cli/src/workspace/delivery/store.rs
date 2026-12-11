use super::{
    generated::{self, Receiver},
    hook, overlord, render,
    types::*,
    unread::Unread,
};
use crate::{
    journal, storage,
    workspace::{Result, generated as ws_generated, images, store, threads},
};
use rusqlite::{Connection, params};
use std::{fs, path::Path, time::Duration};

const ENGINE: &str = "COALESCE((SELECT json_extract(s.document,'$.engine') FROM workspace_sessions s WHERE s.id=c.actor),'')";
const HELD: &str =
    "(SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2)";
const LATEST: &str = "(SELECT json_array(m.sequence,m.body,m.digest,m.recorded_at) FROM workspace_amendments m WHERE m.comment=c.id ORDER BY m.sequence DESC LIMIT 1)";
/// The few bind and revoke requests, copied once per entry: joined inline, the planner walks every earlier request for every comment.
const MAIN_HISTORY: &str = "CREATE TEMP TABLE IF NOT EXISTS main_binds(sequence INTEGER, session TEXT, commission TEXT); CREATE TEMP TABLE IF NOT EXISTS main_revokes(sequence INTEGER, commission TEXT); DELETE FROM main_binds; DELETE FROM main_revokes; INSERT INTO main_binds SELECT sequence, json_extract(request,'$.command.session'), json_extract(request,'$.command.commission') FROM workspace_requests WHERE json_extract(request,'$.command.operation')='bind'; INSERT INTO main_revokes SELECT sequence, json_extract(request,'$.command.commission') FROM workspace_requests WHERE json_extract(request,'$.command.operation')='revoke_commission';";
const UNREAD: &str = "FROM workspace_comments c WHERE thread=?1 AND not_own(c.actor, ?2) AND selected(COALESCE((SELECT session=?2 FROM workspace_threads WHERE id=c.thread),0), EXISTS(SELECT 1 FROM workspace_answers a JOIN workspace_questions q ON q.id=a.question JOIN workspace_commissions m ON m.role='main' AND m.revoked_at IS NULL AND m.session=?2 WHERE a.id=c.id AND EXISTS(SELECT 1 FROM workspace_requests b JOIN workspace_commissions former ON former.id=json_extract(b.request,'$.command.commission') AND former.role='main' WHERE json_extract(b.request,'$.command.operation')='bind' AND json_extract(b.request,'$.command.session')=json_extract(q.document,'$.actor') AND b.sequence=(SELECT MAX(b2.sequence) FROM workspace_requests b2 WHERE json_extract(b2.request,'$.command.operation')='bind' AND json_extract(b2.request,'$.command.commission')=former.id AND b2.sequence<(SELECT sequence FROM workspace_requests WHERE key=q.id)) AND NOT EXISTS(SELECT 1 FROM workspace_requests revoked WHERE json_extract(revoked.request,'$.command.operation')='revoke_commission' AND json_extract(revoked.request,'$.command.commission')=former.id AND revoked.sequence<(SELECT sequence FROM workspace_requests WHERE key=q.id)))), EXISTS(SELECT 1 FROM workspace_returns x JOIN workspace_commissions main ON main.role='main' AND main.revoked_at IS NULL AND main.session=?2 WHERE x.thread=c.thread AND c.sequence<=x.through_sequence AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=x.session),(SELECT COALESCE(MAX(sequence),0) FROM workspace_amendments m WHERE m.comment=c.id))), worker_authored(session_actor(c.actor, EXISTS(SELECT 1 FROM workspace_sessions WHERE id=c.actor)), COALESCE(json_extract(c.source,'$.record.main'), CASE WHEN EXISTS(SELECT 1 FROM main_binds b JOIN workspace_commissions former ON former.id=b.commission WHERE b.session=c.actor AND former.role='main' AND b.sequence<(SELECT sequence FROM workspace_requests WHERE key=c.id) AND NOT EXISTS(SELECT 1 FROM main_revokes r WHERE r.commission=former.id AND r.sequence<(SELECT sequence FROM workspace_requests WHERE key=c.id))) THEN 1 ELSE 0 END), COALESCE((SELECT json_extract(s.document,'$.engine') FROM workspace_sessions s WHERE s.id=c.actor),'')), notice_pending(COALESCE(json_extract(c.source,'$.kind'),'message'), EXISTS(SELECT 1 FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL AND session=?2), EXISTS(SELECT 1 FROM workspace_acknowledgements a JOIN workspace_commissions m ON m.session=a.session AND m.role='main' WHERE a.comment=c.id))) AND outstanding((SELECT amendment FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session=?2),(SELECT COALESCE(MAX(sequence),0) FROM workspace_amendments m WHERE m.comment=c.id))";
const WATCHED: &str = "FROM workspace_deliveries d WHERE seen_at IS NULL AND json_extract(document,'$.hook') IS NULL AND rowid=(SELECT MAX(rowid) FROM workspace_deliveries WHERE session=d.session)";
const NOW: &str = "SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')";
mod undo;

struct Waiting {
    hold: u64,
    oldest: String,
    direct: bool,
}

/// Gives the unread selection its rule: SQLite asks the translated rules for each message.
fn rules(db: &Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    let held = |n: Option<i64>| n.and_then(|n| u64::try_from(n).ok());
    #[rustfmt::skip] db.create_scalar_function("session_actor",2,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(ws_generated::session_actor(&c.get::<String>(0)?,c.get::<bool>(1)?)))?;
    #[rustfmt::skip] db.create_scalar_function("worker_authored",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::worker_authored(c.get::<bool>(0)?,c.get::<bool>(1)?,&c.get::<String>(2)?)))?;
    #[rustfmt::skip] db.create_scalar_function("notice_pending",3,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::notice_pending(&c.get::<String>(0)?,c.get::<bool>(1)?,c.get::<bool>(2)?)))?;
    #[rustfmt::skip] db.create_scalar_function("selected",5,FunctionFlags::SQLITE_DETERMINISTIC,|c| Ok(generated::selected_for(c.get::<bool>(0)?,c.get::<bool>(1)?,c.get::<bool>(2)?,c.get::<bool>(3)?,c.get::<bool>(4)?)))?;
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
    db.execute_batch(MAIN_HISTORY)?;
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
    (id, provider, host): (&str, &str, Option<&str>),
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
    let reply = format!(
        "\nReply on the page: ac workspace reply {thread} 'TEXT'\nAsk the commander a decision on the page: ac workspace ask {thread} 'TEXT' (ask needs manage)\n"
    );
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
        host: host.map(str::to_owned),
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

/// One overlord host's sessions reading: the panes when it answered, else the failure.
struct HostRead {
    name: String,
    base: String,
    panes: Option<Vec<overlord::Pane>>,
    problem: String,
}

fn read_host(base: String, name: String) -> HostRead {
    match overlord::sessions(&base) {
        Ok(panes) => HostRead {
            name,
            base,
            panes: Some(panes),
            problem: String::new(),
        },
        Err(error) => HostRead {
            name,
            base,
            panes: None,
            problem: error.to_string(),
        },
    }
}
/// The controller's own host first, then each peer overlord lists over the tailnet.
fn read_hosts(base: Option<&str>) -> Vec<HostRead> {
    let Some(base) = base else {
        return vec![];
    };
    let (name, peers) = overlord::peers(base).unwrap_or_else(|_| (String::new(), Vec::new()));
    let mut hosts = vec![read_host(base.to_owned(), name.clone())];
    for peer in peers {
        if peer.name != name {
            hosts.push(read_host(peer.url, peer.name));
        }
    }
    hosts
}

fn observe(db: &Connection, hosts: &[HostRead]) -> Result<()> {
    let open: Vec<Delivery> = journal::store::query(db, &format!("SELECT document {WATCHED}"), [])?;
    for delivery in open {
        let panes = match &delivery.host {
            Some(name) => hosts
                .iter()
                .find(|host| host.name == *name)
                .and_then(|host| host.panes.as_deref()),
            None => hosts.first().and_then(|host| host.panes.as_deref()),
        };
        if panes.is_some_and(|panes| {
            panes.iter().any(|pane| {
                let named = pane.latest_request.as_deref().unwrap_or_default();
                generated::seen(
                    runs(&delivery.provider_session, pane),
                    pane.state_approx,
                    named.contains(&delivery.id),
                )
            })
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
    let hosts = read_hosts(base);
    let mut db = storage::database(&path)?;
    observe(&db, &hosts)?;
    for session in waiting {
        if let Err(error) = serve(
            &mut db,
            root,
            &hosts,
            (&session, owed.contains(&session).then_some(marked)),
        ) {
            eprintln!("Agent Company could not deliver input to {session}: {error}");
        }
    }
    if let Some(local) = hosts.first()
        && let Some(panes) = &local.panes
    {
        super::nudge::tick(&mut db, &local.base, panes)?;
    }
    Ok(None)
}

/// The first pane on this host that runs the session, if the host answered with one.
fn matching_pane<'a>(host: &'a HostRead, provider: &str) -> Option<&'a overlord::Pane> {
    host.panes
        .as_deref()
        .and_then(|panes| panes.iter().find(|pane| runs(provider, pane)))
}

fn serve(
    db: &mut Connection,
    root: &Path,
    hosts: &[HostRead],
    (session, channel): (&str, Option<bool>),
) -> Result<()> {
    let session = store::load_session(db, session)?;
    let flying = generated::occupied(&unseen(db, &session.id)?);
    let (known, mut detail, target): (Receiver, String, Option<(&HostRead, String)>) = if hosts
        .is_empty()
    {
        (Receiver::Unconfigured, String::new(), None)
    } else {
        let holding: Vec<&HostRead> = hosts
            .iter()
            .filter(|host| matching_pane(host, &session.provider_session).is_some())
            .collect();
        let panes: Vec<generated::Pane> = holding
            .first()
            .map(|host| {
                let matching: Vec<&overlord::Pane> = host
                    .panes
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter(|pane| runs(&session.provider_session, pane))
                    .collect();
                super::panes::facts(&matching)
            })
            .unwrap_or_default();
        let downed = generated::down(
            &hosts
                .iter()
                .map(|host| host.panes.is_some())
                .collect::<Vec<_>>(),
        );
        let known = generated::addressed(true, downed, holding.len() > 1, &panes, flying);
        let detail = match known {
            Receiver::Unanswered => hosts
                .iter()
                .filter(|host| host.panes.is_none())
                .map(|host| {
                    if host.name.is_empty() {
                        host.problem.clone()
                    } else {
                        format!("{}: {}", host.name, host.problem)
                    }
                })
                .collect::<Vec<_>>()
                .join("; "),
            Receiver::Busy => holding
                .first()
                .and_then(|host| {
                    matching_pane(host, &session.provider_session).map(|pane| pane.state.clone())
                })
                .unwrap_or_default(),
            _ => String::new(),
        };
        let target = match (generated::sendable(known, true), &holding[..]) {
            (true, [host]) => matching_pane(host, &session.provider_session)
                .map(|pane| (*host, pane.pane.clone())),
            _ => None,
        };
        (known, detail, target)
    };
    if let Some((host, pane)) = target
        && let Some((id, text)) = claim(
            db,
            root,
            (
                &session.id,
                &session.provider_session,
                (!host.name.is_empty()).then_some(host.name.as_str()),
            ),
            known,
            None,
        )?
    {
        match overlord::keys(
            &host.base,
            &pane,
            Some(&session.provider_session),
            &id,
            &text,
        ) {
            Ok(None) => {}
            Ok(Some(refusal)) => match undo::undo(db, &session.id, &id) {
                Ok(()) => {
                    detail = refusal;
                }
                Err(error) => {
                    eprintln!("ac: refused delivery {id} was not taken back: {error:#}");
                    if let Err(record) = db.execute(
                        "UPDATE workspace_deliveries SET problem=?2 WHERE id=?1",
                        params![id, undo::undo_failed_problem(&error)],
                    ) {
                        eprintln!("ac: the failed take-back of {id} was not recorded: {record:#}");
                    }
                }
            },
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
