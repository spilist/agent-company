use super::{Journal, Path, Result, Session, load, rules, seat, storage};
use crate::journal::types::Outcome;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const DB: &str = "worker-rotation.sqlite";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Run {
    host: String,
    agent: String,
    session: String,
    task: String,
    test: bool,
    /// Only the controller's peer ledger can set this. An annotation cannot claim a
    /// peer start, so a hand-written run can never manufacture remote evidence.
    #[serde(skip)]
    peer: bool,
}

pub(super) fn annotations(root: &Path) -> Option<Vec<Run>> {
    let file = "worker-runs.json";
    if root
        .join(file)
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        Some(vec![])
    } else {
        load(root, file)
    }
}

pub(in crate::workspace::worker) fn registered(
    root: &Path,
    base: &str,
    name: &str,
    record: &serde_json::Value,
) -> Result<()> {
    let host = super::overlord::host(base)?;
    save(root, name, record, &host)
}

pub(super) fn host_of(root: &Path, session: &str) -> Result<Option<String>> {
    if !root.join(DB).try_exists()? {
        return Ok(None);
    }
    let db = storage::read_database(&root.join(DB))?;
    Ok(db
        .query_row(
            "SELECT host FROM worker_runs WHERE session=?1",
            [session],
            |r| r.get(0),
        )
        .optional()?)
}

pub(super) fn save(root: &Path, name: &str, record: &serde_json::Value, host: &str) -> Result<()> {
    let db = storage::database(&root.join(DB))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS worker_runs(session TEXT PRIMARY KEY, task TEXT NOT NULL, agent TEXT NOT NULL, host TEXT NOT NULL) STRICT;")?;
    db.execute(
        "INSERT INTO worker_runs(session,task,agent,host) VALUES(?1,?2,?3,?4)
         ON CONFLICT(session) DO UPDATE SET task=excluded.task,agent=excluded.agent,host=excluded.host",
        rusqlite::params![
            name,
            record["task"].as_str(),
            record["agent"].as_str(),
            host
        ],
    )?;
    Ok(())
}

fn local_runs(root: &Path) -> Result<Vec<Run>> {
    let db = storage::read_database(&root.join(DB))?;
    let mut stmt = db.prepare("SELECT session,task,agent,host FROM worker_runs")?;
    Ok(stmt
        .query_map([], |r| {
            Ok(Run {
                host: r.get(3)?,
                session: r.get(0)?,
                task: r.get(1)?,
                agent: r.get(2)?,
                test: false,
                peer: false,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

fn confirmed(root: &Path) -> Option<HashSet<(String, String)>> {
    let db = seat::read_db(root)?;
    let mut stmt = db
        .prepare("SELECT name,task FROM seat_starts WHERE state='confirmed'")
        .ok()?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .ok()?
        .collect::<rusqlite::Result<_>>()
        .ok()
}

pub(super) fn inputs(root: &Path) -> impl Serialize {
    // Registrations, confirmed starts and registered peer starts only accumulate.
    // Only a requested start can be deleted, and a peer reservation moves only from
    // reserved to registered to finished, so these counts never repeat an earlier
    // ledger. Count them without decoding every row or invalidating the page on
    // unrelated seat heartbeat writes.
    let registrations = storage::read_database(&root.join(DB)).ok().and_then(|db| {
        db.query_row("SELECT count(*) FROM worker_runs", [], |r| {
            r.get::<_, i64>(0)
        })
        .ok()
    });
    let (starts, peers) = seat::read_db(root).map_or((None, None), |db| {
        (
            db.query_row(
                "SELECT count(*) FROM seat_starts WHERE state='confirmed'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .ok(),
            db.query_row(
                "SELECT count(*), coalesce(sum(state='reserved'), 0), coalesce(sum(state='finished'), 0) FROM peer_starts",
                [],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
            )
            .ok(),
        )
    });
    (annotations(root), registrations, starts, peers)
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Work {
    task: String,
    report: String,
    reported_at: String,
    seat_start: Option<bool>,
}

#[derive(Clone, Default)]
pub(super) struct Records {
    pub running: Vec<String>,
    pub unmatched: Vec<String>,
    pub last: Option<Work>,
    pub test: Option<Work>,
    pub automatic_work: bool,
    pub automatic_test: bool,
}

type History = HashMap<(String, String), Records>;

pub(super) fn collect(
    root: &Path,
    journal: &Journal,
    sessions: &[Session],
    here: &str,
    peers: &std::collections::BTreeMap<String, Option<super::Survey>>,
) -> History {
    let Some(notes) = annotations(root) else {
        return History::new();
    };
    let mut runs = HashMap::new();
    let mut locations = HashMap::new();
    let mut conflicts = HashSet::new();
    let mut record = |run: Run| {
        let location = locations
            .entry(run.session.clone())
            .or_insert_with(|| (run.host.clone(), run.agent.clone()));
        if location.0 != run.host || location.1 != run.agent {
            conflicts.insert(run.session.clone());
        }
        let id = (run.session.clone(), run.task.clone());
        runs.entry(id)
            .and_modify(|old: &mut Run| {
                old.test = rules::test_marked(old.test, run.test);
                old.peer |= run.peer;
            })
            .or_insert(run);
    };
    for run in local_runs(root)
        .unwrap_or_default()
        .into_iter()
        .chain(notes)
    {
        record(run);
    }
    // The controller writes this ledger under the same lock that registers the peer's
    // session, so it names the start even when a later attribution write was lost.
    let peer = super::host::evidence(root);
    let mut pending = HashSet::new();
    for start in peer.iter().flatten() {
        match (&start.agent, start.registered) {
            (Some(agent), true) => record(Run {
                host: start.host.clone(),
                agent: agent.clone(),
                session: start.name.clone(),
                task: start.task.clone(),
                test: false,
                peer: true,
            }),
            _ => {
                pending.insert((start.name.clone(), start.task.clone()));
            }
        }
    }
    let starts = confirmed(root);
    let mut out = History::new();
    let engines: HashMap<_, _> = sessions.iter().map(|s| (&s.id, &s.engine)).collect();
    for task in &journal.tasks {
        if task.state.phase == crate::journal::generated::Phase::Running
            && let Some(sortie) = task
                .sorties
                .iter()
                .find(|s| Some(&s.id) == task.current_sortie.as_ref())
            && let Some(run) = runs.get(&(sortie.owner.clone(), task.id.clone()))
            && (run.host == here || peers.contains_key(&run.host))
        {
            let row = out
                .entry((run.host.clone(), run.agent.clone()))
                .or_default();
            let matched =
                !conflicts.contains(&run.session) && engines.get(&run.session) == Some(&&run.agent);
            let tasks = if matched {
                &mut row.running
            } else {
                &mut row.unmatched
            };
            tasks.push(task.id.clone());
        }
    }
    let mut reports = journal
        .tasks
        .iter()
        .flat_map(|t| t.reports.iter().map(move |r| (t, r)))
        .collect::<Vec<_>>();
    reports.sort_by_key(|(_, r)| (&r.recorded_at, &r.id));
    let mut ranks = HashMap::new();
    for (index, (task, report)) in reports.into_iter().enumerate() {
        let Some(run) = runs.get(&(report.actor.clone(), task.id.clone())) else {
            continue;
        };
        let key = (run.host.clone(), run.agent.clone());
        let sortie = task.sorties.iter().find(|s| s.id == report.sortie);
        let delivery = rules::Delivery {
            unique_host: !conflicts.contains(&report.actor),
            matching_host: run.host == here || peers.contains_key(&run.host),
            matching_engine: engines.get(&report.actor) == Some(&&run.agent),
            matching_task: run.task == task.id,
            matching_owner: sortie.is_some_and(|s| s.owner == run.session),
            matching_sortie: sortie.is_some_and(|s| s.basis == report.basis),
            delivered: report.outcome == Outcome::Delivered,
        };
        if !rules::attributed(&delivery) {
            continue;
        }
        let local = run.host == here;
        let automatic = rules::automatic_delivery(
            local,
            starts
                .as_ref()
                .is_some_and(|s| s.contains(&(run.session.clone(), run.task.clone()))),
            run.peer,
        );
        // An unreadable ledger or an unfinished registration leaves the origin unknown; a
        // readable ledger without a matching row is a hand-started or offered session.
        let known = if local {
            starts.is_some()
        } else {
            peer.is_some() && !pending.contains(&(run.session.clone(), run.task.clone()))
        };
        let work = Work {
            task: task.id.clone(),
            report: report.id.clone(),
            reported_at: report.recorded_at.clone(),
            seat_start: known.then_some(automatic),
        };
        let row = out.entry(key.clone()).or_default();
        let rank = ranks.entry(key).or_insert(0);
        if rules::replace_last(&delivery, run.test, *rank, index as u64 + 1) {
            row.automatic_work |= automatic;
            row.last = Some(work);
            *rank = index as u64 + 1;
        } else if run.test {
            row.automatic_test |= automatic;
            row.test = Some(work);
        }
    }
    out
}
