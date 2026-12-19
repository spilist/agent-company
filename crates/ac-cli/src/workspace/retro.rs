mod actions;
#[cfg(test)]
mod clock_tests;
mod friction;

use super::{
    Result,
    board::generated::retro_due,
    operations,
    types::{Command, Request, Target},
};
use crate::journal::types::Task;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use std::{path::Path, time::Duration};

/// The default KST clock hour of the first daily retro.
pub const DEFAULT_HOUR: u64 = 9;
/// The default KST clock minute.
pub const DEFAULT_MINUTE: u64 = 0;
/// The default period in hours, one daily window.
pub const DEFAULT_PERIOD: u64 = 24;
/// The smallest period in hours, one hour.
pub const MIN_PERIOD: u64 = 1;
/// The largest period in hours, one week.
pub const MAX_PERIOD: u64 = 168;
const HOUR_KEY: &str = "retro_hour_kst";
const MINUTE_KEY: &str = "retro_minute_kst";
const PERIOD_KEY: &str = "retro_period_hours";
const INSTALL_KEY: &str = "retro_install_unix";

/// The stored retro schedule: a KST clock time and a period in hours.
#[derive(Debug, Clone)]
pub struct Settings {
    pub hour: u64,
    pub minute: u64,
    pub period_hours: u64,
}

fn setting(db: &Connection, key: &str, default: u64) -> Result<u64> {
    let stored: Option<i64> = db
        .query_row(
            "SELECT value FROM workspace_settings WHERE key=?1",
            [key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(stored.unwrap_or(default as i64).try_into()?)
}

/// The stored schedule, or the defaults when nothing is stored yet.
pub fn settings(db: &Connection) -> Result<Settings> {
    Ok(Settings {
        hour: setting(db, HOUR_KEY, DEFAULT_HOUR)?,
        minute: setting(db, MINUTE_KEY, DEFAULT_MINUTE)?,
        period_hours: setting(db, PERIOD_KEY, DEFAULT_PERIOD)?,
    })
}

fn store(db: &Connection, key: &str, value: u64) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value as i64],
    )?;
    Ok(())
}

/// Set the schedule; the commander alone may call this, with a reason.
pub fn execute(db: &Connection, request: &Request) -> Result<serde_json::Value> {
    let Command::Retro {
        hour,
        minute,
        period_hours,
        reason,
    } = &request.command
    else {
        return Err("A retro operation is required".into());
    };
    if *hour >= 24 {
        return Err("Retro hour (KST) must be 0 to 23".into());
    }
    if *minute >= 60 {
        return Err("Retro minute must be 0 to 59".into());
    }
    if !(MIN_PERIOD..=MAX_PERIOD).contains(period_hours) {
        return Err(format!("Retro period must be {MIN_PERIOD} to {MAX_PERIOD} hours").into());
    }
    operations::nonblank(reason, "Retro reason")?;
    store(db, HOUR_KEY, *hour)?;
    store(db, MINUTE_KEY, *minute)?;
    store(db, PERIOD_KEY, *period_hours)?;
    Ok(json!({"hour": hour, "minute": minute, "period_hours": period_hours, "reason": reason}))
}

/// The retro thread ids, boldest first, for board ordering.
pub fn thread_ids(db: &Connection) -> Result<Vec<String>> {
    let mut stmt = db.prepare("SELECT thread FROM workspace_retros ORDER BY window_end DESC")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .map(|r| r.map_err(Into::into))
        .collect::<Result<Vec<_>>>()?;
    Ok(ids)
}

/// The snapshot view of the schedule and the boldest retro so far.
pub fn view(db: &Connection) -> Result<super::types::Retro> {
    let s = settings(db)?;
    let latest: Option<(String, String, String, String, String)> = db
        .query_row(
            "SELECT id,thread,window_start,window_end,next_proposal FROM workspace_retros ORDER BY window_end DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .optional()?;
    Ok(super::types::Retro {
        time_kst: format!("{:02}:{:02}", s.hour, s.minute),
        period_hours: s.period_hours,
        latest: latest.map(
            |(id, thread, start, end, proposal)| super::types::RetroLatest {
                id,
                thread,
                window_start: start,
                window_end: end,
                next_proposal: proposal,
            },
        ),
    })
}

/// The last retro window end as unix seconds, or zero when none exists.
fn last_end(db: &Connection) -> Result<u64> {
    let end: Option<String> =
        db.query_row("SELECT MAX(window_end) FROM workspace_retros", [], |row| {
            row.get::<_, Option<String>>(0)
        })?;
    let Some(end) = end else {
        return Ok(0);
    };
    let secs: i64 = db.query_row("SELECT CAST(strftime('%s',?1) AS INTEGER)", [&end], |row| {
        row.get(0)
    })?;
    Ok(u64::try_from(secs).unwrap_or(0))
}

fn install_unix(db: &Connection) -> Result<u64> {
    setting(db, INSTALL_KEY, 0)
}

struct Window {
    start: String,
    end: String,
    at: String,
}

fn due(db: &Connection, clock: &str) -> Result<Option<Window>> {
    let s = settings(db)?;
    let last = last_end(db)?;
    let install = install_unix(db)?;
    // SQLite keeps 'now' stable within one step, including across KST midnight.
    let (now, midnight, at): (i64, i64, String) = db.query_row(
        "SELECT unixepoch(?1), unixepoch(?1,'+9 hours','start of day','-9 hours'),
                strftime('%Y-%m-%dT%H:%M:%fZ',?1)",
        [clock],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let midnight = u64::try_from(midnight)?;
    let scheduled = midnight + s.hour * 3600 + s.minute * 60;
    if !retro_due(
        last,
        install,
        now.try_into()?,
        midnight,
        scheduled,
        s.period_hours * 3600,
    ) {
        return Ok(None);
    }
    let since = if last == 0 { install } else { last };
    let start = db.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%SZ',?1,'unixepoch')",
        [i64::try_from(since)?],
        |row| row.get(0),
    )?;
    let end = format!("{}Z", &at[..19]);
    Ok(Some(Window { start, end, at }))
}

struct Retrospective {
    actions: String,
    completed: Vec<String>,
    blocked: Vec<String>,
    decisions: Vec<String>,
    promises: Vec<String>,
    overdue: u64,
}

fn title_of(task: &Task) -> String {
    task.requirements().title.clone()
}

/// Window bounds are seconds; stored times carry milliseconds, so compare
/// second prefixes instead of raw text at the boundary.
fn in_window(at: &str, start: &str, end: &str) -> bool {
    at[..19.min(at.len())] >= start[..19] && at[..19.min(at.len())] <= end[..19]
}

/// Only recorded items in the window are listed, each with its id and time;
/// a kind with nothing recorded says so instead of inventing a number.
fn collect(db: &Connection, start: &str, end: &str) -> Result<Retrospective> {
    let tasks: Vec<Task> =
        crate::journal::store::query(db, "SELECT document FROM tasks ORDER BY id", [])?;
    let mut completed = vec![];
    let mut blocked = vec![];
    for task in &tasks {
        let title = title_of(task);
        for a in &task.assessments {
            if a.verdict == crate::journal::types::Verdict::Accept
                && in_window(&a.recorded_at, start, end)
            {
                completed.push(format!("{} ({}, {})", title, task.id, a.recorded_at));
            }
        }
        for r in &task.reports {
            if r.outcome == crate::journal::types::Outcome::Waiting
                && in_window(&r.recorded_at, start, end)
            {
                blocked.push(format!("{} ({}, {})", title, task.id, r.recorded_at));
            }
        }
    }
    let mut stmt = db.prepare(
        "SELECT c.body,coalesce(json_extract(q.document,'$.recognition.recorded_at'),c.recorded_at),c.id
         FROM workspace_answers a JOIN workspace_comments c ON c.id=a.id JOIN workspace_questions q ON q.id=a.question
         WHERE c.actor='commander' ORDER BY 2,c.sequence",
    )?;
    let decisions: Vec<String> = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .map(|r| r.map_err(Into::into))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|(_, at, _)| in_window(at, start, end))
        .map(|(body, at, id)| {
            format!(
                "{} ({}, {})",
                body.lines().next().unwrap_or_default(),
                id,
                at
            )
        })
        .collect();
    let mut q = db.prepare(
        "SELECT c.id,c.body,p.deadline,c.recorded_at,CAST(strftime('%s',p.deadline) AS INTEGER)<unixepoch(?1) FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE p.resolution IS NULL ORDER BY p.deadline",
    )?;
    let rows: Vec<(String, String, String, String, bool)> = q
        .query_map([end], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })?
        .map(|r| r.map_err(Into::into))
        .collect::<Result<Vec<_>>>()?;
    let overdue = rows.iter().filter(|r| r.4).count() as u64;
    let promises: Vec<String> = rows
        .into_iter()
        .map(|(id, body, deadline, at, late)| {
            format!(
                "{} · 마감 {}{} ({}, {})",
                body.lines().next().unwrap_or_default(),
                deadline,
                if late { " (연체)" } else { "" },
                id,
                at
            )
        })
        .collect();
    Ok(Retrospective {
        actions: actions::summary(db, &tasks)?,
        completed,
        blocked,
        decisions,
        promises,
        overdue,
    })
}

/// The daily mutation run's test review as last reported, so that main reads it once a day;
/// a missing or expired reading says so instead of passing for "nothing to judge".
fn test_review(db: &Connection) -> Result<String> {
    // Freshness is the board's own rule, so the retro and the board never disagree.
    let readings = super::readings::all(db)?;
    let line = |subject: &str| match readings
        .iter()
        .filter(|c| c.subject == subject)
        .max_by_key(|c| &c.observed_at)
    {
        None => "관측되지 않았습니다".to_owned(),
        Some(c) if c.stale => format!("만료된 읽기 ({}): {}", c.observed_at, c.summary),
        Some(c) => format!("{} ({}): {}", c.reported.name(), c.observed_at, c.summary),
    };
    Ok(format!(
        "일일 테스트 검토\n- {}\nOverlord 양방향 점검\n- {}\n메인은 새 변경과 열린 PR을 대조하고 도입·독립 기여·보류 근거를 남기세요. 미관측이면 양쪽을 직접 확인하세요.",
        line("mutation test review"),
        line("Overlord exchange")
    ))
}

fn section(name: &str, items: &[String]) -> String {
    if items.is_empty() {
        format!("{name}\n- 해당 기록 없음")
    } else {
        format!(
            "{name}\n{}",
            items
                .iter()
                .map(|i| format!("- {i}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    }
}

fn retro_id(window_end: &str) -> String {
    format!("retro-{}", window_end.replace(['-', ':', 'T', 'Z'], ""))
}

pub(super) fn post(db: &Connection, key: &str, thread: &str, body: &str, at: &str) -> Result<()> {
    let request = Request {
        key: key.into(),
        actor: "controller".into(),
        acting: None,
        command: Command::Comment {
            opinion_only: None,
            landing_review: None,
            thread: thread.into(),
            body: body.into(),
            images: None,
            image_releases: None,
            in_reply_to: None,
            request_reply: None,
            reply_digest: None,
            outcome: None,
            reason: None,
            report: None,
        },
    };
    operations::append_comment(db, &request, thread, body, at)?;
    Ok(())
}

/// Publish at most one due window per controller check.
pub fn tick(root: &Path) -> Result<Option<Duration>> {
    tick_at(root, "now")
}

fn tick_at(root: &Path, clock: &str) -> Result<Option<Duration>> {
    let path = root.join("journal.sqlite3");
    let needs_install = {
        let db = crate::storage::read_database(&path)?;
        last_end(&db)? == 0 && install_unix(&db)? == 0
    };
    if needs_install {
        let mut conn = crate::storage::database(&path)?;
        let tx = crate::journal::store::begin(&mut conn)?;
        if last_end(&tx)? == 0 && install_unix(&tx)? == 0 {
            let now: i64 = tx.query_row("SELECT unixepoch(?1)", [clock], |row| row.get(0))?;
            store(&tx, INSTALL_KEY, now.try_into()?)?;
        }
        tx.commit()?;
        return Ok(Some(Duration::from_secs(60)));
    }
    let window = {
        let db = crate::storage::read_database(&path)?;
        due(&db, clock)?
    };
    if window.is_none() {
        return Ok(Some(Duration::from_secs(60)));
    }
    let mut conn = crate::storage::database(&path)?;
    let tx = crate::journal::store::begin(&mut conn)?;
    // Re-read inside the write lock so two ticks cannot post twice.
    let Some(Window { start, end, at }) = due(&tx, clock)? else {
        tx.commit()?;
        return Ok(Some(Duration::from_secs(60)));
    };
    let id = retro_id(&end);
    let thread = format!("{id}-thread");
    let r = collect(&tx, &start, &end)?;
    let limit = super::wip::limit(&tx)?;
    let open = super::wip::open_count(&tx)?;
    let summary = format!(
        "열린 목표 {open} / {limit} · 완료 {}건 · 대기 보고 {}건 · 기한이 지난 약속 {}건",
        r.completed.len(),
        r.blocked.len(),
        r.overdue
    );
    let body = format!(
        "회고 {start} ~ {end} (UTC)\n{}\n{summary}\n{}\n{}\n{}\n{}\n{}\n{}\n레거시에서 옮긴 것\n- 이관 원장이 없어 확인할 수 없습니다.",
        r.actions,
        section("끝난 일", &r.completed),
        section("막힌 일", &r.blocked),
        section("사령관 결정", &r.decisions),
        section("열린 약속", &r.promises),
        section(
            "PR 마찰 (미기록은 미확인) · 반복 원인 하나의 담당자와 다음 작업 결과를 답글로 남기세요",
            &friction::lines(&tx, &start, &end)?
        ),
        test_review(&tx)?,
    );
    tx.execute(
        "INSERT OR IGNORE INTO workspace_threads(id,target_key,target,revision,generation,session) VALUES (?1,'main',?2,1,1,NULL)",
        params![thread, serde_json::to_string(&Target::Main)?],
    )?;
    super::threads::initial_route(&tx, &thread, None)?;
    post(&tx, &format!("{id}-body"), &thread, &body, &at)?;
    tx.execute(
        "INSERT OR IGNORE INTO workspace_retros(id,thread,window_start,window_end,next_proposal,created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![id, thread, start, end, summary, at],
    )?;
    tx.commit()?;
    Ok(None)
}
