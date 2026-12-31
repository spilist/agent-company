use super::{
    Connection, Result,
    observation::receivers_of,
    prior,
    selection::{ENGINE, UNREAD, rules},
    threads::{self, connection},
};
use crate::delivery::{
    generated,
    types::{Message, Notices, Pending, Projection, Targets, told},
};
use rusqlite::{functions::FunctionFlags, params};
use std::collections::{BTreeMap, HashSet};

pub(in crate::delivery) struct Waiting {
    pub(super) hold: u64,
    pub(super) oldest: String,
    pub(super) direct: bool,
}

impl Waiting {
    pub(super) fn read(db: &Connection, thread: &str, session: &str) -> Result<Self> {
        let oldest: Option<String> = db
            .prepare_cached(&format!("SELECT MIN(recorded_at) {UNREAD}"))?
            .query_row(params![thread, session], |r| r.get(0))?;
        let direct = db
            .prepare_cached(&format!("SELECT DISTINCT {ENGINE} {UNREAD}"))?
            .query_map(params![thread, session], |r| r.get::<_, String>(0))?
            .any(|engine| engine.is_ok_and(|engine| !generated::automated(&engine)));
        Ok(Self {
            hold: threads::held(db, thread)?,
            oldest: oldest.unwrap_or_default(),
            direct,
        })
    }
    pub(super) fn due(&self, db: &Connection, at: &str) -> Result<bool> {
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
    pub(super) fn due_at(&self, db: &Connection) -> Result<Option<String>> {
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

pub(in crate::delivery) fn targets(
    db: &Connection,
    session: Option<&str>,
    notices: &Notices,
) -> Result<(BTreeMap<String, bool>, Targets)> {
    let routes = threads::read(db, |_, _| Ok(()))?;
    refresh(db, None, &routes, notices)?;
    let mut waiting = BTreeMap::new();
    let mut targets = Targets::new();
    let columns = "MAX(c.actor='commander'),json_group_array(json_object('id',c.id,'digest',c.latest_digest))";
    visit_unread(db, session, &routes, None, columns, |_, id, row| {
        let held = waiting.entry(id.to_owned()).or_default();
        *held = generated::pending_commander(*held, row.get(1)?);
        let versions: Vec<Message> = serde_json::from_str(&row.get::<_, String>(2)?)?;
        targets.entry(id.to_owned()).or_default().extend(versions);
        Ok(())
    })?;
    for messages in targets.values_mut() {
        messages.sort_by(|a, b| a.id.cmp(&b.id).then(a.digest.cmp(&b.digest)));
    }
    Ok((waiting, targets))
}

pub(crate) fn ended(db: &Connection, session: &str) -> Result<bool> {
    let ended: bool = db.query_row(
        "SELECT NOT (EXISTS(SELECT 1 FROM workspace_commissions c WHERE c.revoked_at IS NULL AND c.session=?1) OR EXISTS(SELECT 1 FROM workspace_grants g WHERE g.session=?1 AND g.revoked_at IS NULL AND NOT (json_extract(g.document,'$.scope.kind') IS 'target' AND NOT EXISTS(SELECT 1 FROM json_each(g.document,'$.capabilities') x WHERE x.value IS NOT 'work') AND EXISTS(SELECT 1 FROM tasks t WHERE 'task:'||t.id=json_extract(g.document,'$.scope.key') AND json_extract(t.document,'$.state.phase') IN ('accepted','cancelled')))) OR EXISTS(SELECT 1 FROM workspace_threads th LEFT JOIN tasks t ON th.target_key='task:'||t.id WHERE th.session=?1 AND json_extract(th.target,'$.kind') IS 'task' AND json_extract(t.document,'$.state.phase') IS NOT 'accepted' AND json_extract(t.document,'$.state.phase') IS NOT 'cancelled')) AND (EXISTS(SELECT 1 FROM workspace_comments WHERE actor=?1) OR EXISTS(SELECT 1 FROM workspace_grants WHERE session=?1) OR EXISTS(SELECT 1 FROM workspace_commissions c WHERE EXISTS(SELECT 1 FROM json_each(c.document,'$.sessions') x WHERE x.value=?1)))",
        [session],
        |r| r.get(0),
    )?;
    Ok(ended && !connection::live(db)?.values().any(|s| s == session))
}

#[derive(Clone, Copy)]
pub struct Within<'a> {
    pub threads: &'a HashSet<String>,
    pub history: bool,
}

#[derive(Clone, Copy)]
pub enum View {
    Count,
    Board { detail: bool },
}

pub(in crate::delivery) fn pending(
    db: &Connection,
    session: Option<&str>,
    view: View,
    notices: &Notices,
) -> Result<Vec<Pending>> {
    let routes = threads::read(db, |_, _| Ok(()))?;
    pending_for(db, session, (&routes, notices), None, view)
}

pub fn pending_for<C>(
    db: &Connection,
    session: Option<&str>,
    (every, notices): (&[crate::threads::types::Thread<C>], &Notices<C>),
    only: Option<Within<'_>>,
    view: View,
) -> Result<Vec<Pending>> {
    let reach = only.filter(|only| !only.history).map(|only| only.threads);
    refresh(db, reach, every, notices)?;
    pending_refreshed(db, session, every, only, view)
}

pub(super) fn refresh<C>(
    db: &Connection,
    reach: Option<&HashSet<String>>,
    every: &[crate::threads::types::Thread<C>],
    notices: &Notices<C>,
) -> Result<()> {
    rules(db, reach)?;
    prior::refresh(db, reach)?;
    let (answered, subject) = (notices.answered, notices.subject);
    #[rustfmt::skip] db.create_scalar_function("answered_review",4,FunctionFlags::SQLITE_DETERMINISTIC,move |c| Ok(answered(&c.get::<String>(0)?,&c.get::<String>(1)?,&c.get::<String>(2)?,c.get(3)?)))?;
    #[rustfmt::skip] db.create_scalar_function("review_subject",1,FunctionFlags::SQLITE_DETERMINISTIC,move |c| Ok(subject(&c.get::<String>(0)?)))?;
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS live_notices(id TEXT PRIMARY KEY) WITHOUT ROWID;
        DELETE FROM live_notices;
        CREATE TEMP TABLE IF NOT EXISTS retired_notices(id TEXT PRIMARY KEY) WITHOUT ROWID;
        DELETE FROM retired_notices;",
    )?;
    let mut keep = db.prepare("INSERT INTO live_notices VALUES(?1)")?;
    for id in (notices.live)(db, every)? {
        keep.execute([id])?;
    }
    let mut drop = db.prepare("INSERT INTO retired_notices VALUES(?1)")?;
    for id in (notices.retired)(db)? {
        drop.execute([id])?;
    }
    Ok(())
}

fn pending_refreshed<C>(
    db: &Connection,
    session: Option<&str>,
    every: &[crate::threads::types::Thread<C>],
    only: Option<Within<'_>>,
    view: View,
) -> Result<Vec<Pending>> {
    let mut pending = vec![];
    let details = if matches!(view, View::Board { detail: true }) {
        "json_group_array(json_object('id',c.id,'actor',c.actor,'recorded_at',c.recorded_at,'body',c.latest_body,'digest',c.latest_digest,'amended_at',c.latest_at))"
    } else {
        "'[]'"
    };
    let columns = format!("json_group_array(c.id) FILTER (WHERE c.actor='commander'),{details}");
    visit_unread(
        db,
        session,
        every,
        only,
        &columns,
        |thread, session, row| {
            pending.push(Pending {
                count: usize::try_from(row.get::<_, i64>(0)?)?,
                commander: serde_json::from_str(&row.get::<_, String>(1)?)?,
                messages: serde_json::from_str(&row.get::<_, String>(2)?)?,
                due_at: match view {
                    View::Board { .. } => due(db, thread, session)?,
                    View::Count => None,
                },
                thread: thread.to_owned(),
                session: session.to_owned(),
            });
            Ok(())
        },
    )?;
    Ok(pending)
}

fn visit_unread<C>(
    db: &Connection,
    session: Option<&str>,
    every: &[crate::threads::types::Thread<C>],
    only: Option<Within<'_>>,
    columns: &str,
    mut visit: impl FnMut(&str, &str, &rusqlite::Row<'_>) -> Result<()>,
) -> Result<()> {
    let main = crate::threads::lifecycle::main_session(db)?;
    let mut unread = db.prepare(&format!(
        "SELECT COUNT(*),{columns} {UNREAD} HAVING COUNT(*)>0"
    ))?;
    for thread in every
        .iter()
        .filter(|thread| only.is_none_or(|only| only.threads.contains(&thread.id)))
    {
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
            if let Some(row) = unread.query(params![thread.id, session])?.next()? {
                visit(&thread.id, session, row)?;
            }
        }
    }
    Ok(())
}

fn due(db: &Connection, thread: &str, session: &str) -> Result<Option<String>> {
    if threads::held(db, thread)? == 0 {
        return Ok(None);
    }
    Waiting::read(db, thread, session)?.due_at(db)
}

pub fn stopped_refreshed<C>(
    db: &Connection,
    owners: &std::collections::BTreeSet<&str>,
    every: &[crate::threads::types::Thread<C>],
) -> Result<Projection> {
    let mut found = Projection::default();
    for owner in owners {
        let session = Some(*owner);
        let mut seen = receivers_of(db, session)?;
        seen.retain(|seen| told(seen).is_some());
        if !seen.is_empty() {
            let view = View::Board { detail: false };
            let own = pending_refreshed(db, session, every, None, view)?;
            found.receivers.extend(seen);
            found.pending.extend(own);
        }
    }
    Ok(found)
}

/// Run the production unread selection for one thread and receiver after the
/// stored main history and prior receipts are refreshed, without the caller's
/// full pending scan. Used only by the generated receipt-fact correspondence.
#[cfg(test)]
pub fn receipt_fact_selected_ids(
    db: &Connection,
    thread: &str,
    session: &str,
) -> Result<Vec<String>> {
    refresh(db, None, &[], &<Notices>::NONE)?;
    let mut rows = db.prepare(&format!("SELECT c.id {UNREAD} ORDER BY c.sequence"))?;
    let selected = rows
        .query_map([thread, session], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(selected)
}
