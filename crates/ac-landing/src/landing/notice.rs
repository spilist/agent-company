//! A parked integration may need main even after the review request was delivered.
use super::{
    Result, Work, checkout,
    external::{self, Receipt},
    manual, queue, repair,
};
use crate::{
    board, conversation, delivery::Notices, lifecycle, repositories, storage, types::Thread,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use std::cell::OnceCell;

fn key(work: &Work, check: &Value) -> String {
    let identity = json!([work.task, work.report, check["head"], check["base"]]);
    format!(
        "install-needed-{}",
        storage::digest(identity.to_string().as_bytes())
    )
}

pub(super) type Main = OnceCell<std::result::Result<String, String>>;

pub(super) fn fetched(cache: &Main) -> Result<&str> {
    cache
        .get_or_init(|| {
            checkout::primary()
                .and_then(|repo| checkout::main_ref(&repo))
                .map_err(|e| e.to_string())
        })
        .as_deref()
        .map_err(|error| format!("Fetched main unreadable, decision kept waiting. {error}").into())
}

pub(super) fn current(check: &Value, view: &Value, work: &Work, main: &Main) -> Result<bool> {
    let receipt = Receipt {
        evidence: check["review"].clone(),
    };
    Ok(check["ready"] == false
        && check["head"].as_str().is_some_and(super::oid)
        && receipt.verdict(view, &work.task, &work.report).0 == "pass"
        && check["base"].as_str().is_some_and(super::oid)
        && check["base"].as_str() == Some(fetched(main)?))
}

pub(super) fn tell(
    db: &Connection,
    view: &Value,
    work: &Work,
    check: &Value,
    main: &Main,
    issue: bool,
) -> Result<Option<u64>> {
    let id = key(work, check);
    if !current(check, view, work, main)? {
        return Ok(None);
    }
    let Some(recorded) = db
        .query_row(
            "SELECT recorded_at FROM workspace_comments WHERE id=?1",
            [&id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    else {
        if !issue {
            return Ok(None);
        }
        let text = format!(
            "Installation decision required for {} report {}. Review passed for integration {} on base {}. Check the evidence and record the separate installation choice per docs/Landing.md (Who decides).",
            work.task, work.report, check["head"], check["base"]
        );
        repair::notice(db, work, id, &text)?;
        return Ok(Some(0));
    };
    // Relative SQLite times such as "now" would renew the wait on every pass.
    Ok(crate::task_time::timestamp(&recorded).and_then(|at| {
        std::time::Duration::try_from(time::OffsetDateTime::now_utc() - at)
            .ok()
            .map(|age| age.as_secs())
    }))
}

pub const fn notices<C>() -> Notices<C> {
    Notices {
        live,
        retired: retired_reviews,
        sources,
        answered: external::answered,
        subject: external::subject,
    }
}

fn live<C>(db: &Connection, threads: &[Thread<C>]) -> Result<Vec<String>> {
    let mut live = Vec::new();
    live_installs(db, threads, &mut live)?;
    live_assessments(db, threads, &mut live)?;
    crate::schedule::premortem::live(db, threads, &mut live, manual::report_wait)?;
    Ok(live)
}

fn sources(db: &Connection) -> Result<Vec<String>> {
    let mut seen = Vec::new();
    for (table, rows) in [
        (
            "workspace_schedule_runs",
            "json_array(COUNT(finished_at),MAX(finished_at))",
        ),
        (
            "landing_progress",
            "json_group_array(json_array(task,report,status))",
        ),
        (
            "landing_checks",
            "json_group_array(json_array(report,snapshot))",
        ),
    ] {
        if db.table_exists(None, table)? {
            seen.push(db.query_row(&format!("SELECT {rows} FROM {table}"), [], |r| r.get(0))?);
        }
    }
    if db.table_exists(None, "landing_publication_bindings")?
        && db.column_exists(None, "landing_publication_bindings", "sequence")?
    {
        seen.push(db.query_row(
            "SELECT json_group_array(json_array(report,base,head,confirmed,sequence))
             FROM (SELECT report,base,head,confirmed,sequence FROM landing_publication_bindings ORDER BY rowid)",
            [], |r| r.get(0),
        )?);
    }
    Ok(seen)
}

fn retired_reviews(db: &Connection) -> Result<Vec<String>> {
    if !db.table_exists(None, "landing_publication_bindings")?
        || !db.column_exists(None, "landing_publication_bindings", "sequence")?
    {
        return Ok(Vec::new());
    }
    let mut cached: std::collections::HashMap<String, Vec<(String, String, i64, i64)>> =
        std::collections::HashMap::new();
    let mut rows = db.prepare(
        "SELECT c.id,c.thread,c.body FROM workspace_comments c
         WHERE c.actor='controller' AND c.id GLOB 'review-needed-*'
         AND NOT EXISTS(SELECT 1 FROM workspace_amendments m WHERE m.comment=c.id)",
    )?;
    let mut stale = Vec::new();
    let mut rows = rows.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let thread: String = row.get(1)?;
        let body: String = row.get(2)?;
        let Some(request) = external::request_binding(&thread, &body) else {
            continue;
        };
        let bindings = match cached.entry(request.report.clone()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut query = db.prepare(
                    "SELECT base,head,confirmed,sequence FROM landing_publication_bindings
                     WHERE report=?1 ORDER BY sequence,rowid",
                )?;
                let rows = query
                    .query_map([&request.report], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                entry.insert(rows)
            }
        };
        let Some(own) = bindings.iter().find(|(base, head, confirmed, _)| {
            *confirmed == 1 && base == &request.base && head == &request.head
        }) else {
            continue;
        };
        let later_different = bindings.iter().any(|(base, head, confirmed, sequence)| {
            *confirmed == 1 && *sequence > own.3 && (base != &request.base || head != &request.head)
        });
        if later_different {
            stale.push(id);
        }
    }
    Ok(stale)
}

// As for ended duty posts, suppress obsolete notices before reserving delivery.
// Read the questions and comments in the claim transaction, without a recursive show.
fn live_installs<C>(db: &Connection, threads: &[Thread<C>], live: &mut Vec<String>) -> Result<()> {
    if !queue::enabled() || !db.table_exists(None, "landing_checks")? {
        return Ok(());
    }
    let mut pending = db.prepare(
        "SELECT c.id,t.document,l.snapshot FROM workspace_comments c
        JOIN landing_progress p ON p.task=c.thread AND p.status='active'
        JOIN landing_checks l ON l.report=p.report
        JOIN tasks t ON t.id=p.task AND json_extract(t.document,'$.latest_report')=p.report
        WHERE c.actor='controller' AND c.id GLOB 'install-needed-*'
        AND json_extract(t.document,'$.state.phase')='reported'
        AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a
            JOIN workspace_commissions m ON m.session=a.session AND m.role='main' WHERE a.comment=c.id)",
    )?;
    let mut rows = pending.query([])?;
    let mut view = None;
    let base = OnceCell::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let task: Value = serde_json::from_str(row.get_ref(1)?.as_str()?)?;
        let Ok(check) = serde_json::from_str::<Value>(row.get_ref(2)?.as_str()?) else {
            continue;
        };
        let Some(report) = task["reports"].as_array().and_then(|r| r.last()) else {
            continue;
        };
        if report["id"] != task["latest_report"]
            || report["outcome"] != "delivered"
            || repositories::task_repository(db, &task)? != "ac"
            || !queue::eligible(db, report)?
        {
            continue;
        }
        let work: Work = serde_json::from_value(json!({
            "task":task["id"], "report":report["id"], "commit":report["commit"]
        }))?;
        if id != key(&work, &check) {
            continue;
        }
        if view.is_none() {
            let main = lifecycle::main_session(db)?;
            view = Some(
                json!({"questions":conversation::questions(db, threads, main.as_deref())?,
                "comments":board::comments::read_comments(db, threads)?}),
            );
        }
        let view = view.as_ref().unwrap();
        if current(&check, view, &work, &base).unwrap_or(false)
            && manual::installation(
                view,
                &work.task,
                report,
                &check["screens"],
                queue::asks_main(report),
                check["head"].as_str().unwrap_or_default(),
            )?
            .needs_main
        {
            live.push(id);
        }
    }
    Ok(())
}

/// Main hears of that turn once, and only when main judges the report. The key is the same at
/// every pass and restart, so a report installed before this notice existed is told once too.
pub(super) fn installed(
    db: &Connection,
    mains: &lifecycle::Mains,
    actor: &str,
    task: &Value,
    work: &Work,
) -> Result<()> {
    let id = board::assess_key(&work.task, &work.report);
    let named = task["revisions"].as_array().and_then(|r| r.last());
    let named = named.and_then(|r| r["consumer"].as_str());
    let mut reports = task["reports"].as_array().into_iter().flatten();
    let reporter = reports.find(|r| r["id"] == task["latest_report"]);
    let reporter = reporter.and_then(|r| r["actor"].as_str());
    if named.is_none_or(|named| mains.shown(named, reporter) != actor)
        || db
            .prepare("SELECT 1 FROM workspace_comments WHERE id=?1")?
            .exists([&id])?
    {
        return Ok(());
    }
    let text = format!(
        "Report {} of task {} is installed, and you are its judge. Check the installed result against the original and the report evidence, then assess the report.",
        work.report, work.task
    );
    repair::notice(db, work, id, &text)
}

/// Delivery types the notice only while the Board still reads the report as main's assessment:
/// the report is current and installed, main judges it, and no question or recorded wait holds it.
/// The notice builds the Board's own row (`board::work_row`, `GoalWork::hold_report`) and asks it
/// (`GoalWork::assessing`). The row is never queued here, since only installed (`done`) rows are
/// read: Board `an_installed_report_is_assessed_as_unqueued` proves a done queue step leaves the
/// assessment unchanged, and the delivery test checks that the Board's queue reads `done` so.
fn live_assessments<C>(
    db: &Connection,
    threads: &[Thread<C>],
    live: &mut Vec<String>,
) -> Result<()> {
    if !queue::enabled() || !db.table_exists(None, "landing_progress")? {
        return Ok(());
    }
    let mains = lifecycle::Mains::read(db)?;
    let mut pending = db.prepare(
        "SELECT c.id,p.task,p.report,t.document FROM workspace_comments c
        JOIN landing_progress p ON p.task=c.thread AND p.status='done'
        JOIN tasks t ON t.id=p.task AND json_extract(t.document,'$.latest_report')=p.report
        AND json_extract(t.document,'$.state.phase')='reported'
        WHERE c.actor='controller' AND c.id GLOB 'assess-due-*'
        AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a
            JOIN workspace_commissions m ON m.session=a.session AND m.role='main' WHERE a.comment=c.id)",
    )?;
    let mut rows = pending.query([])?;
    let mut read = None;
    while let Some(row) = rows.next()? {
        let (id, task, report): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        // One unreadable row never stops delivery to anyone else.
        if id != board::assess_key(&task, &report) {
            continue;
        }
        let Ok(document) =
            serde_json::from_str::<crate::journal::types::Task>(row.get_ref(3)?.as_str()?)
        else {
            continue;
        };
        if read.is_none() {
            let asked = conversation::questions(db, threads, None)?;
            let asks = board::asks(threads, &asked);
            read = Some((lifecycle::main_session(db)?, asked, asks));
        }
        let (main, asked, asks) = read.as_ref().unwrap();
        // The goal's repository names where a worker starts; it plays no part in the assessment.
        let mut row = board::work_row(&document, &None, threads, asks, None, &mains);
        if row
            .hold_report(db, asked, &report, manual::report_wait)
            .is_ok()
            && row.assessing(main.as_deref())
        {
            live.push(id);
        }
    }
    Ok(())
}
