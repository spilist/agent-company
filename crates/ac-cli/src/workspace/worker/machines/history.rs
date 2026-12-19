use super::{Path, Result, load, rules, seat, storage};
use crate::journal::types::Outcome;
use crate::{journal::Journal, workspace::types::Session};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const DB: &str = "worker-rotation.sqlite";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Run {
    host: String,
    agent: String,
    #[serde(default)]
    worker: String,
    #[serde(default)]
    profile: String,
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
    db.execute_batch("CREATE TABLE IF NOT EXISTS worker_runs(session TEXT PRIMARY KEY, task TEXT NOT NULL, agent TEXT NOT NULL, worker TEXT NOT NULL DEFAULT '', worker_profile TEXT NOT NULL DEFAULT '', host TEXT NOT NULL) STRICT;")?;
    let _ = db.execute(
        "ALTER TABLE worker_runs ADD COLUMN worker TEXT NOT NULL DEFAULT ''",
        [],
    );
    let _ = db.execute(
        "ALTER TABLE worker_runs ADD COLUMN worker_profile TEXT NOT NULL DEFAULT ''",
        [],
    );
    let worker = record["worker"]
        .as_str()
        .or_else(|| record["agent"].as_str())
        .unwrap_or_default();
    let profile = record["worker_profile"]
        .as_str()
        .or_else(|| record["account_binding"]["route"]["profile"].as_str())
        .unwrap_or_default();
    db.execute(
        "INSERT INTO worker_runs(session,task,agent,worker,worker_profile,host) VALUES(?1,?2,?3,?4,?5,?6)
         ON CONFLICT(session) DO UPDATE SET task=excluded.task,agent=excluded.agent,worker=excluded.worker,worker_profile=excluded.worker_profile,host=excluded.host",
        rusqlite::params![
            name,
            record["task"].as_str(),
            record["agent"].as_str(),
            worker,
            profile,
            host
        ],
    )?;
    Ok(())
}

fn local_runs(root: &Path) -> Result<Vec<Run>> {
    let db = storage::read_database(&root.join(DB))?;
    let columns: Vec<String> = db
        .prepare("PRAGMA table_info(worker_runs)")?
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(std::result::Result::ok)
        .collect();
    let worker = if columns.iter().any(|name| name == "worker") {
        "worker"
    } else {
        "agent"
    };
    let profile = if columns.iter().any(|name| name == "worker_profile") {
        "worker_profile"
    } else {
        "''"
    };
    let sql = format!("SELECT session,task,agent,{worker},{profile},host FROM worker_runs");
    let mut stmt = db.prepare(&sql)?;
    Ok(stmt
        .query_map([], |r| {
            Ok(Run {
                host: r.get(5)?,
                session: r.get(0)?,
                task: r.get(1)?,
                agent: r.get(2)?,
                worker: r.get(3)?,
                profile: r.get(4)?,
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
    pub last: Option<Work>,
    pub test: Option<Work>,
    pub automatic_work: bool,
    pub automatic_test: bool,
}

type History = HashMap<(String, String, String, String), Records>;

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
    let mut locations: HashMap<String, (String, String, String, String, bool, bool)> =
        HashMap::new();
    let mut conflicts = HashSet::new();
    let mut record = |mut run: Run| {
        let worker_given = !run.worker.is_empty();
        let profile_given = !run.profile.is_empty();
        let location = locations.entry(run.session.clone()).or_insert_with(|| {
            (
                run.host.clone(),
                run.worker.clone(),
                run.agent.clone(),
                run.profile.clone(),
                worker_given,
                profile_given,
            )
        });
        let worker_differs = worker_given && location.4 && location.1 != run.worker;
        let profile_differs = profile_given && location.5 && location.3 != run.profile;
        if location.0 != run.host || location.2 != run.agent || worker_differs || profile_differs {
            conflicts.insert(run.session.clone());
        }
        if location.1.is_empty() || (!location.4 && worker_given) {
            location.1 = run.worker.clone();
            location.4 = worker_given;
        }
        if location.3.is_empty() || (!location.5 && profile_given) {
            location.3 = run.profile.clone();
            location.5 = profile_given;
        }
        if run.worker.is_empty() {
            run.worker = if location.1.is_empty() {
                run.agent.clone()
            } else {
                location.1.clone()
            };
        }
        if run.profile.is_empty() {
            run.profile = location.3.clone();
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
                worker: agent.clone(),
                profile: String::new(),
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
        let key = (
            run.host.clone(),
            run.worker.clone(),
            run.agent.clone(),
            run.profile.clone(),
        );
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
