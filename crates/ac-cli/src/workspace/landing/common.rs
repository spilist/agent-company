use super::{
    Result, Work,
    checks::Priority,
    failure::{Failure, Site},
    generated, repair, serial, supervisor,
};
use crate::workspace::worker::resume::repair_key;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone)]
struct Retry {
    failure: Failure,
    sequence: u64,
    remedy: Option<String>,
}

fn live(db: &Connection) -> Result<BTreeMap<Site, Vec<Retry>>> {
    let mut groups = BTreeMap::<Site, Vec<Retry>>::new();
    let mut query = db.prepare(
        "SELECT p.task, p.report, p.failure, p.remedy, j.sequence, t.document
         FROM landing_progress p JOIN tasks t ON t.id=p.task JOIN journal j ON j.key=p.report
         WHERE p.status='retry' AND p.failure IS NOT NULL
           AND json_extract(t.document,'$.state.phase')='reported'
           AND json_extract(t.document,'$.latest_report')=p.report
         ORDER BY j.sequence",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let Ok(failure) = serde_json::from_str::<Failure>(row.get_ref(2)?.as_str()?) else {
            continue;
        };
        let task: Value = serde_json::from_str(row.get_ref(5)?.as_str()?)?;
        let work = &failure.work;
        let Some(item) = task["reports"]
            .as_array()
            .and_then(|reports| reports.last())
        else {
            continue;
        };
        if work.task != row.get_ref(0)?.as_str()?
            || work.report != row.get_ref(1)?.as_str()?
            || item["id"] != work.report
            || item["commit"] != work.commit
            || item["outcome"] != "delivered"
            || !serial::eligible(db, item)?
            || supervisor::task_repository(db, &task).as_deref().ok() != Some("ac")
        {
            continue;
        }
        groups.entry(failure.site.clone()).or_default().push(Retry {
            failure,
            sequence: row.get::<_, i64>(4)?.try_into()?,
            remedy: row.get(3)?,
        });
    }
    Ok(groups)
}

#[derive(Default)]
pub(super) struct Offers(BTreeMap<String, Vec<Retry>>);

struct Assignment {
    report: Option<String>,
    run: u64,
}

fn assignments(db: &Connection) -> Result<BTreeMap<Site, Assignment>> {
    let mut active = BTreeMap::new();
    let mut query = db.prepare(
        "SELECT p.failure, p.task, p.report, json_extract(r.request,'$.command.resume_trigger'),
            json_extract(t.document,'$.latest_report')
         FROM landing_progress p JOIN tasks t ON t.id=p.task
         JOIN workspace_threads w ON w.id=p.task
         JOIN workspace_requests r ON r.key=w.session||'-assign'
         WHERE p.status='retry' AND p.failure IS NOT NULL
           AND json_extract(t.document,'$.state.phase') IN ('ready','running','reported')
           AND json_extract(t.document,'$.latest_report') IS NOT p.report
           AND json_extract(r.request,'$.command.thread')=p.task
           AND json_extract(r.request,'$.command.resume_report')=p.report
           AND json_extract(r.request,'$.command.expected.revision')+1=json_extract(t.document,'$.state.revision')
           AND json_extract(r.receipt,'$.boundary')='authenticated_workspace'
           AND json_extract(r.receipt,'$.result.session')=w.session
           AND json_extract(r.receipt,'$.result.generation')=w.generation",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let Ok(failure) = serde_json::from_str::<Failure>(row.get_ref(0)?.as_str()?) else {
            continue;
        };
        let work = &failure.work;
        if row.get_ref(1)?.as_str()? == work.task
            && row.get_ref(2)?.as_str()? == work.report
            && row.get::<_, Option<String>>(3)? == Some(repair_key(&work.task, &work.report))
        {
            active.insert(
                failure.site,
                Assignment {
                    report: row.get(4)?,
                    run: failure.run,
                },
            );
        }
    }
    Ok(active)
}

impl Offers {
    pub(super) fn prepare(
        db: &Connection,
        root: &Path,
        actor: &str,
        repo: &Path,
        candidates: &[(String, Work)],
        holds: &mut Vec<String>,
    ) -> Result<Self> {
        let mut offers = Self::default();
        let main = std::cell::OnceCell::new();
        let groups = live(db)?;
        if groups.is_empty() {
            return Ok(offers);
        }
        let assigned = assignments(db)?;
        let busy = db
            .prepare(
                "SELECT 1 FROM landing_install_fence UNION ALL
            SELECT 1 FROM landing_checks WHERE CASE WHEN json_valid(snapshot)
            THEN json_type(snapshot,'$.publishing')='true' ELSE 0 END",
            )?
            .exists([])?;
        let mut attempted =
            db.prepare("SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2")?;
        for (site, retries) in groups {
            if retries.iter().any(|row| {
                row.remedy
                    .as_ref()
                    .is_some_and(|r| candidates.iter().any(|(_, w)| w.report == *r))
            }) {
                continue;
            }
            let mut runs = BTreeSet::new();
            let donors: Vec<_> = retries
                .iter()
                .filter(|row| row.remedy.is_none() && runs.insert(row.failure.run))
                .cloned()
                .collect();
            let mut nominated = false;
            let owner = assigned.get(&site);
            let returned = owner.and_then(|a| a.report.as_ref());
            if !busy
                && !donors.is_empty()
                && (donors.len() >= 2 || returned.is_some())
                && let Ok(base) = main.get_or_init(|| {
                    crate::slots::line(repo, &["rev-parse", "--verify", "refs/remotes/origin/main"])
                })
            {
                for (_, work) in candidates {
                    let fresh = !attempted.exists([&work.task, &work.report])?;
                    let repairing = returned == Some(&work.report)
                        && owner.is_some_and(|a| !runs.contains(&a.run));
                    if generated::repair_offer(
                        donors.len() as u64 + u64::from(repairing),
                        fresh,
                        fresh && site.changes(repo, base, &work.commit),
                    ) {
                        offers
                            .0
                            .entry(work.report.clone())
                            .or_default()
                            .extend(donors);
                        nominated = true;
                        break;
                    }
                }
            }
            let mut requested = false;
            for row in &retries {
                let work = &row.failure.work;
                if row.remedy.as_deref().is_some_and(|r| !r.is_empty()) {
                    db.execute("UPDATE landing_progress SET remedy='' WHERE task=?1 AND report=?2 AND status='retry'",
                        [&work.task, &work.report])?;
                }
                requested |= previous(db, work)?;
            }
            if !requested
                && !nominated
                && !owner.is_some_and(|a| a.report.is_none())
                && !(busy
                    && returned.is_some_and(|id| candidates.iter().any(|(_, w)| &w.report == id)))
            {
                let first = &retries[0].failure;
                let facts = json!({"run_id":first.run.to_string(),"failed_jobs":["rust / Hooks, Rust tests and native observers"]});
                let body = format!(
                    "{} Attempt {}. {}",
                    repair::retry_body(&first.work, &facts, 0, 0),
                    first.attempt,
                    site.location()
                );
                if let Err(error) = repair::comment(db, root, actor, &first.work, body) {
                    holds.push(format!("Repair for {} held. {error}", first.work.report));
                }
            }
        }
        Ok(offers)
    }

    pub(super) fn priority(&self, work: &Work, prior: Priority) -> Priority {
        if let Priority::Eligible(0) = prior
            && let Some(first) = self
                .0
                .get(&work.report)
                .and_then(|rows| rows.iter().map(|r| r.sequence).min())
        {
            return Priority::Repair(first);
        }
        prior
    }

    pub(super) fn claim(&self, db: &Connection, work: &Work) -> Result<()> {
        for row in self.0.get(&work.report).into_iter().flatten() {
            let target = &row.failure.work;
            db.execute(
                "UPDATE landing_progress SET remedy=?1
                WHERE task=?2 AND report=?3 AND status='retry' AND remedy IS NULL",
                params![work.report, target.task, target.report],
            )?;
        }
        Ok(())
    }
}

pub(super) fn installed(db: &Connection, repo: &Path, work: &Work, result: &Value) -> Result<()> {
    let (Some(base), Some(installed)) = (result["base"].as_str(), result["installed"].as_str())
    else {
        return Ok(());
    };
    let exact = result["action"] == "done" && result["reported"] == work.commit;
    let fenced = db
        .prepare(
            "SELECT 1 FROM landing_install_fence
        WHERE task=?1 AND report=?2 AND merged_commit=?3",
        )?
        .exists(params![work.task, work.report, installed])?;
    for (site, group) in live(db)? {
        let changed = std::cell::OnceCell::new();
        for retry in group {
            let target = &retry.failure.work;
            let matched = retry.remedy.as_deref() == Some(&work.report);
            if generated::repair_resume(
                matched,
                exact,
                fenced,
                matched && *changed.get_or_init(|| site.changes(repo, base, installed)),
            ) {
                db.execute(
                    "UPDATE landing_progress SET status='active', remedy=''
                    WHERE task=?1 AND report=?2 AND status='retry' AND remedy=?3",
                    params![target.task, target.report, work.report],
                )?;
            }
        }
    }
    Ok(())
}

pub(in crate::workspace) fn trigger(db: &Connection, task: &str, report: &str) -> Result<bool> {
    if !db.column_exists(None, "landing_progress", "remedy")? {
        return Ok(true);
    }
    Ok(db
        .query_row(
            "SELECT failure IS NOT NULL, status='retry', coalesce(remedy,'')<>''
         FROM landing_progress WHERE task=?1 AND report=?2",
            [task, report],
            |r| Ok(generated::repair_trigger(r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .unwrap_or(true))
}

pub(super) fn defer(db: &Connection, work: &Work, observed: &Value) -> Result<bool> {
    let Ok(failure) = serde_json::from_value::<Failure>(observed["failure"].clone()) else {
        return Ok(false);
    };
    if observed["ci"] != "failure"
        || failure.work.task != work.task
        || failure.work.report != work.report
        || failure.work.commit != work.commit
    {
        return Ok(false);
    }
    let saved = db.execute(
        "UPDATE landing_progress SET failure=?1,remedy=NULL
         WHERE task=?2 AND report=?3 AND status='active' AND failure IS NULL
         AND NOT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?4)",
        params![
            serde_json::to_string(&failure)?,
            work.task,
            work.report,
            repair_key(&work.task, &work.report)
        ],
    )?;
    Ok(saved == 1)
}

pub(super) fn previous(db: &Connection, work: &Work) -> Result<bool> {
    Ok(db
        .prepare(
            "SELECT 1 FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id
        WHERE c.thread=?1 AND c.id=?2 AND (c.actor='commander' OR json_type(c.source,'$.record.main')='true')
          AND json_extract(r.receipt,'$.boundary')='authenticated_workspace'
          AND json_extract(r.receipt,'$.actor')=c.actor
          AND json_extract(r.receipt,'$.key')=c.id
          AND json_extract(r.receipt,'$.result.comment')=c.id
          AND json_extract(r.receipt,'$.result.thread')=c.thread",
        )?
        .exists(params![
            work.task,
            repair_key(&work.task, &work.report)
        ])?)
}
