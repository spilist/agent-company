use super::{
    Backlog, claim,
    hosts::{HostRead, observe, read_hosts, verdict},
    observation, undo, unseen,
};
use crate::{
    delivery::{
        generated::{self, Receiver},
        nudge, overlord,
        types::{Channel, Checks, Message},
    },
    storage,
    threads::session_list,
};
use ac_agents::Result;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub fn tick(
    root: &Path,
    base: Option<&str>,
    endpoint: &str,
    primary: bool,
    backlog: &Backlog,
) -> Result<Option<Duration>> {
    let (path, checks) = (root.join("journal.sqlite3"), &backlog.checks);
    let (mut waiting, marked, nudging, mut open, targets);
    {
        let db = storage::read_database(&path)?;
        let selected = backlog.read(&db, root, endpoint)?;
        let main = selected.main;
        if primary && main.is_none() {
            return Ok(Some(selected.recheck));
        }
        let belongs = |id: &str| (main.as_deref() == Some(id)) == primary;
        open = selected.open;
        open.retain(|d| belongs(&d.session));
        (waiting, marked) = (selected.waiting, selected.marked);
        targets = selected.targets;
        nudging = primary && selected.nudging;
        waiting.retain(|id, _| belongs(id));
        backlog.forget_outside(belongs, &waiting)?;
        if waiting.is_empty() && open.is_empty() && !nudging {
            return Ok(Some(selected.recheck));
        }
    }
    let started = Instant::now();
    let hosts = read_hosts(base);
    let finished = Instant::now();
    let mut roster: Vec<_> = hosts
        .iter()
        .map(|host| (host.name.clone(), host.base.clone()))
        .collect();
    roster.sort_unstable();
    let mut db = storage::database(&path)?;
    observe(&db, &hosts, open)?;
    for (session, needs_hook) in waiting {
        if let Err(error) = serve(
            &mut db,
            root,
            &hosts,
            (
                &session,
                needs_hook.then_some(marked),
                targets.get(&session).map(Vec::as_slice),
            ),
            checks,
            |missed| backlog.confirm_absent(&session, (started, finished), &roster, missed),
        ) {
            let _ = backlog.confirm_absent(&session, (started, finished), &roster, None);
            eprintln!("Agent Company could not deliver input to {session}: {error}");
        }
    }
    if nudging {
        nudge::tick(&mut db, &hosts, &checks.notices)?;
    }
    Ok(None)
}

fn known_agent(agent: &str) -> bool {
    ac_agents::worker::worker(agent).is_some()
}

fn could_run(engine: &str, agent: &str, observed: Option<&str>, legacy: bool) -> bool {
    if agent == "shell" {
        return false;
    }
    if let Some(observed) = observed {
        return !known_agent(observed) || (known_agent(agent) && observed == agent);
    }
    if !legacy {
        return true;
    }
    if generated::automated(engine) {
        return false;
    }
    match (known_agent(engine), known_agent(agent)) {
        (true, true) => engine == agent,
        _ => true,
    }
}

fn observed_agent(db: &Connection, session: &str) -> Result<(Option<String>, bool)> {
    let agent = db
        .query_row(
            "SELECT json_extract(document,'$.agent') FROM workspace_deliveries WHERE session=?1 AND json_extract(document,'$.agent') IS NOT NULL ORDER BY rowid DESC LIMIT 1",
            [session],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    let legacy = agent.is_none()
        && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_deliveries WHERE session=?1 AND json_extract(document,'$.agent') IS NULL AND json_extract(document,'$.hook') IS NOT 1)",
            [session],
            |r| r.get(0),
        )?;
    Ok((agent, legacy))
}

pub(super) fn serve(
    db: &mut Connection,
    root: &Path,
    hosts: &[HostRead],
    (session, channel, surveyed): (&str, Option<bool>, Option<&[Message]>),
    checks: &Checks,
    confirm: impl FnOnce(Option<&[Message]>) -> Result<bool>,
) -> Result<()> {
    let session = session_list::load_session(db, session)?;
    let flying = generated::occupied(&unseen(db, &session.id)?);
    let (known, found) = verdict(hosts, &session.provider_session, flying);
    let absent = known == Receiver::Unmatched && super::ended(db, &session.id)?;
    let uncertain = if absent {
        let (observed, legacy) = observed_agent(db, &session.id)?;
        hosts
            .iter()
            .flat_map(|h| h.panes.iter().flatten())
            .any(|p| {
                could_run(&session.engine, &p.agent, observed.as_deref(), legacy)
                    && (p.state_approx
                        || p.session_id
                            .as_deref()
                            .is_none_or(|id| id.trim().is_empty()))
            })
    } else {
        false
    };
    let known = if uncertain {
        Receiver::Approximate
    } else {
        known
    };
    let ended_gone = absent && !uncertain;
    let confirmed = confirm(if ended_gone { surveyed } else { None })?;
    if ended_gone && !confirmed {
        return Ok(());
    }
    let mut detail = match known {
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
        Receiver::Busy => found
            .map(|(host, pane)| host.busy(&hosts[0], pane))
            .unwrap_or_default(),
        _ if ended_gone => "The session ended; its selected messages were not delivered".into(),
        _ => String::new(),
    };
    let target = found.filter(|_| generated::sendable(known, true));
    let failed = |db: &Connection, id: &str, problem: String| {
        db.execute(
            "UPDATE workspace_deliveries SET problem=?2 WHERE id=?1",
            params![id, problem],
        )
    };
    let (mut refused, mut refusal) = (vec![], None);
    if let Some((host, pane)) = target
        && let Some((id, text, _typing)) = claim(
            db,
            root,
            (
                &session.id,
                &session.provider_session,
                (!host.name.is_empty()).then_some(host.name.as_str()),
            ),
            Some(pane.agent.as_str()),
            known,
            Channel::Pane(&mut detail),
            checks,
        )?
    {
        match overlord::deliver(&host.base, pane, &session.provider_session, &id, &text) {
            Ok(None) => {}
            Ok(Some((cause, reason))) => match undo::undo(db, &session.id, &id) {
                Ok(delivery) => {
                    refused = delivery.messages;
                    refusal = Some(cause);
                    detail = if host.name == hosts[0].name {
                        reason
                    } else {
                        format!("{}: {reason}", host.name)
                    };
                }
                Err(error) => {
                    eprintln!("ac: refused delivery {id} was not taken back: {error:#}");
                    if let Err(record) = failed(db, &id, undo::undo_failed_problem(&error)) {
                        eprintln!("ac: the failed take-back of {id} was not recorded: {record:#}");
                    }
                }
            },
            Err(error) => {
                failed(db, &id, error.to_string())?;
            }
        }
    }
    let proven = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_deliveries WHERE session=?1 AND json_extract(document,'$.hook'))", [&session.id], |r| r.get(0))?;
    let off = generated::channel_note(channel.is_some(), channel == Some(true), proven);
    let said = [detail, off].into_iter().filter(|part| !part.is_empty());
    let record = |db: &Connection, missed| {
        observation::note(
            db,
            &session.id,
            known,
            said.collect::<Vec<_>>().join(" · "),
            (refused, refusal),
            target
                .as_ref()
                .map(|(h, p)| (h.base.as_str(), p.pane.as_str())),
            missed,
        )
    };
    if !ended_gone {
        return record(db, vec![]);
    }
    let tx = crate::journal::store::begin(db)?;
    if super::ended(&tx, &session.id)? {
        let (_, mut current) = super::targets(&tx, Some(&session.id), &checks.notices)?;
        if let Some(current) = current.remove(&session.id)
            && surveyed == Some(current.as_slice())
        {
            record(&tx, current)?;
            tx.commit()?;
        }
    }
    Ok(())
}
