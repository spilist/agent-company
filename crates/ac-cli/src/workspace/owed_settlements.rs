use super::{
    Result, generated,
    messages::{EVENTS, ROUTES},
};
use crate::workspace::threads::MESSAGE;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Default)]
pub struct Settlements {
    pub reply_and_resolution: HashMap<String, (u64, u64)>,
    pub by_plain_reply: HashSet<String>,
}

struct Author {
    actor: String,
    receiver: Option<bool>,
    main: Option<bool>,
    sequence: i64,
}

enum Route {
    Main,
    Session(Option<String>),
}

#[derive(Default)]
struct Pending {
    thread: String,
    versions: u64,
    messages: BTreeMap<String, (String, bool)>,
}

impl Pending {
    fn plain_settles(&self, legacy: bool) -> bool {
        self.messages.values().next().is_some_and(|(_, edited)| {
            generated::plain_reply_settles(
                self.messages.len() as u64,
                self.versions == 1,
                legacy && !edited,
            )
        })
    }
    fn close(&mut self, settled: &mut Settlements) {
        if self.plain_settles(false) {
            settled.by_plain_reply.extend(self.messages.keys().cloned());
        }
        self.messages.clear();
    }
}

pub fn read(db: &Connection, only: Option<&str>) -> Result<Settlements> {
    let mut events = db.prepare(&EVENTS.replace("{is_message}", MESSAGE))?;
    let mut rows = events.query([only])?;
    let mut settled = Settlements::default();
    let mut routes = HashMap::new();
    let mut pending = Pending::default();
    while let Some(row) = rows.next()? {
        let thread: String = row.get("thread")?;
        if thread != pending.thread {
            pending.close(&mut settled);
            pending.versions = u64::try_from(row.get::<_, i64>("posts")?)? - 1;
            pending.thread = thread;
        }
        let sequence: i64 = row.get("sequence")?;
        let order = u64::try_from(sequence)?;
        let kind: String = row.get("kind")?;
        let mut answered = || -> Result<bool> {
            let Some(actor) = row.get("actor")? else {
                return Ok(false);
            };
            let author = Author {
                actor,
                receiver: row.get("receiver")?,
                main: row.get("main")?,
                sequence: row.get("written")?,
            };
            received_when_written(db, &mut routes, &pending.thread, &author)
        };
        if kind == "note" {
            let legacy = row.get::<_, Option<bool>>("receiver")?.is_none();
            if pending.plain_settles(legacy) && answered()? {
                for id in std::mem::take(&mut pending.messages).into_keys() {
                    settled.reply_and_resolution.insert(id, (order, 0));
                }
            }
            continue;
        }
        let id: String = row.get("id")?;
        let Some(digest): Option<String> = row.get("digest")? else {
            continue;
        };
        if kind == "post" || kind == "edit" {
            pending.versions += 1;
            pending.messages.insert(id, (digest, kind == "edit"));
        } else if pending
            .messages
            .get(&id)
            .is_some_and(|(current, _)| generated::reply_matches(&id, current, &id, &digest))
            && (kind == "resolved" || answered()?)
        {
            pending.messages.remove(&id);
            let orders = if kind == "resolved" {
                (0, order)
            } else {
                (order, 0)
            };
            settled.reply_and_resolution.insert(id, orders);
        }
    }
    pending.close(&mut settled);
    Ok(settled)
}

fn received_when_written(
    db: &Connection,
    routes: &mut HashMap<String, Vec<(i64, Route)>>,
    thread: &str,
    author: &Author,
) -> Result<bool> {
    if let Some(receiver) = author.receiver {
        return Ok(receiver);
    }
    let main = match author.main {
        Some(main) => main,
        None => bound(db, &author.actor, author.sequence)?,
    };
    if !routes.contains_key(thread) {
        routes.insert(thread.to_owned(), route_history(db, thread)?);
    }
    let route = routes[thread]
        .iter()
        .rfind(|(sequence, _)| *sequence <= author.sequence);
    Ok(match route {
        Some((_, Route::Main)) => main,
        Some((_, Route::Session(session))) => session.as_ref() == Some(&author.actor),
        None => {
            let (follows, assigned) = db
                .query_row(
                    "SELECT route_role IS 'main',session IS ?2 FROM workspace_threads WHERE id=?1",
                    params![thread, author.actor],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .unwrap_or((false, false));
            crate::workspace::delivery::generated::responder(follows, main, assigned)
        }
    })
}

fn bound(db: &Connection, session: &str, sequence: i64) -> Result<bool> {
    Ok(db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM main_binds WHERE session=?1 AND sequence<?2 AND ?2<until)",
        )?
        .query_row(params![session, sequence], |r| r.get(0))?)
}

fn route_history(db: &Connection, thread: &str) -> Result<Vec<(i64, Route)>> {
    let mut statement = db.prepare_cached(ROUTES)?;
    let mut rows = statement.query([thread])?;
    let (mut history, mut follows_main) = (Vec::new(), false);
    while let Some(row) = rows.next()? {
        let sequence: i64 = row.get(0)?;
        let session: Option<String> = row.get(2)?;
        if row.get_ref(1)?.as_str()? == "take" {
            if let Some(taker) = &session
                && follows_main
                && bound(db, taker, sequence)?
            {
                continue;
            }
        } else {
            follows_main = session.is_none();
        }
        let route = match session {
            None => Route::Main,
            session => Route::Session(session),
        };
        history.push((sequence, route));
    }
    Ok(history)
}
