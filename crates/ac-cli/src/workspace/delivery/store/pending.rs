use super::{Connection, ENGINE, Result, UNREAD, prior, rules, threads};
use crate::workspace::delivery::{
    generated,
    types::{Pending, PendingMessage, Projection},
};
use rusqlite::params;
use std::collections::HashSet;

pub(in crate::workspace::delivery) struct Waiting {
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

#[derive(Clone, Copy)]
pub(in crate::workspace) struct Within<'a> {
    pub threads: &'a HashSet<String>,
    pub history: bool,
}

pub(in crate::workspace) fn pending_for<C>(
    db: &Connection,
    session: Option<&str>,
    every: &[crate::workspace::types::Thread<C>],
    only: Option<Within<'_>>,
    markers_only: bool,
    detail: bool,
    deadline: impl Fn(&str, &str) -> Result<Option<String>>,
) -> Result<Vec<Pending>> {
    let reach = only.filter(|only| !only.history).map(|only| only.threads);
    rules(db, reach)?;
    prior::refresh(db, reach)?;
    crate::workspace::landing::notice::refresh(db, every)?;
    crate::workspace::landing::notice::refresh_assessments(db, every)?;
    crate::workspace::schedule::premortem::refresh(db, every)?;
    pending_refreshed(db, session, every, only, markers_only, detail, deadline)
}

fn pending_refreshed<C>(
    db: &Connection,
    session: Option<&str>,
    every: &[crate::workspace::types::Thread<C>],
    only: Option<Within<'_>>,
    markers_only: bool,
    detail: bool,
    deadline: impl Fn(&str, &str) -> Result<Option<String>>,
) -> Result<Vec<Pending>> {
    let mut pending = vec![];
    let main = crate::workspace::lifecycle::main_session(db)?;
    let suffix = if markers_only {
        "AND c.actor='commander'"
    } else {
        ""
    };
    let details = if detail {
        "json_group_array(json_object('id',c.id,'actor',c.actor,'recorded_at',c.recorded_at,'body',c.latest_body,'digest',c.latest_digest,'amended_at',c.latest_at))"
    } else {
        "'[]'"
    };
    let mut unread = db.prepare(&format!(
        "SELECT COUNT(*),json_group_array(c.id) FILTER (WHERE c.actor='commander'),{details} {UNREAD} {suffix}"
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
            let (count, ids, messages): (i64, String, String) = unread
                .query_row(params![thread.id, session], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?;
            if count > 0 {
                let messages: Vec<PendingMessage> = serde_json::from_str(&messages)?;
                pending.push(Pending {
                    commander: serde_json::from_str(&ids)?,
                    messages,
                    due_at: deadline(&thread.id, session)?,
                    thread: thread.id.clone(),
                    session: session.to_owned(),
                    count: usize::try_from(count)?,
                });
            }
        }
    }
    Ok(pending)
}

pub(super) fn due(db: &Connection, thread: &str, session: &str) -> Result<Option<String>> {
    if threads::held(db, thread)? == 0 {
        return Ok(None);
    }
    Waiting::read(db, thread, session)?.due_at(db)
}

pub fn stopped_refreshed<C>(
    db: &Connection,
    owners: &std::collections::BTreeSet<&str>,
    every: &[crate::workspace::types::Thread<C>],
) -> Result<Projection> {
    let mut found = Projection::default();
    for owner in owners {
        let session = Some(*owner);
        let mut seen = super::receivers_of(db, session)?;
        seen.retain(|seen| crate::workspace::board::told(seen).is_some());
        if !seen.is_empty() {
            let when = |thread: &str, id: &str| due(db, thread, id);
            let own = pending_refreshed(db, session, every, None, false, false, when)?;
            found.receivers.extend(seen);
            found.pending.extend(own);
        }
    }
    Ok(found)
}
