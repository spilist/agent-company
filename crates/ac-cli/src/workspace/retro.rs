use super::{
    Result,
    board::generated::retro_due,
    operations, threads,
    types::{Command, Question, Request, Target},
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

/// The first scheduled KST time today as a UTC string and unix seconds.
fn first_due(db: &Connection, s: &Settings) -> Result<(String, u64)> {
    let utc: String = db.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', date('now','+9 hours') || ' ' || printf('%02d:%02d:00',?1,?2), '-9 hours')",
        params![s.hour as i64, s.minute as i64],
        |row| row.get(0),
    )?;
    let secs: i64 = db.query_row("SELECT CAST(strftime('%s',?1) AS INTEGER)", [&utc], |row| {
        row.get(0)
    })?;
    Ok((utc, u64::try_from(secs).unwrap_or(0)))
}

fn install_unix(db: &Connection) -> Result<u64> {
    setting(db, INSTALL_KEY, 0)
}

/// The due window as `(start, end)` UTC strings, read without writing anything.
/// The window ends at creation time, so a retro written at the scheduled KST
/// time covers the past period from then. The first retro follows the first
/// scheduled KST time after install, so a controller installed after today's
/// time waits for tomorrow's instead of backfilling.
fn due(db: &Connection) -> Result<Option<(String, String)>> {
    let s = settings(db)?;
    let period_secs = s.period_hours * 3600;
    let now_secs: i64 =
        db.query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |row| {
            row.get(0)
        })?;
    let now = u64::try_from(now_secs).unwrap_or(0);
    let last = last_end(db)?;
    if last == 0 {
        let install = install_unix(db)?;
        if install == 0 {
            return Ok(None);
        }
        let (_, mut first_secs) = first_due(db, &s)?;
        if first_secs <= install {
            first_secs += 86400;
        }
        if !retro_due(0, now, first_secs) {
            return Ok(None);
        }
    } else {
        if !retro_due(last, now, period_secs) {
            return Ok(None);
        }
        // The clock time still applies after the first retro, so changing the
        // hour moves the next fire time instead of keeping the last creation
        // time of day.
        let minutes: i64 = db.query_row(
            "SELECT CAST(strftime('%H','now','+9 hours') AS INTEGER)*60+CAST(strftime('%M','now','+9 hours') AS INTEGER)",
            [],
            |row| row.get(0),
        )?;
        if minutes < (s.hour * 60 + s.minute) as i64 {
            return Ok(None);
        }
    }
    let end: String = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now')", [], |row| {
        row.get(0)
    })?;
    let start: String = db.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now',?1)",
        [format!("-{} hours", s.period_hours)],
        |row| row.get(0),
    )?;
    Ok(Some((start, end)))
}

struct Retrospective {
    completed: Vec<String>,
    blocked: Vec<String>,
    decisions: Vec<String>,
    promises: Vec<String>,
    migrated: Vec<String>,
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
    let mut migrated = vec![];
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
        // No migration ledger exists yet, so legacy-migrated work is the
        // legacy-named work that was active in the window, with its time.
        let hay = title.to_lowercase() + &task.requirements().requirements.to_lowercase();
        let active: Vec<&str> = task
            .reports
            .iter()
            .map(|r| r.recorded_at.as_str())
            .chain(task.assessments.iter().map(|a| a.recorded_at.as_str()))
            .filter(|at| in_window(at, start, end))
            .collect();
        if let Some(last_axis) = active.iter().max()
            && (hay.contains("레거시") || hay.contains("legacy"))
        {
            migrated.push(format!("{} ({}, {})", title, task.id, last_axis));
        }
    }
    let mut stmt = db.prepare(
        "SELECT c.body,c.recorded_at,c.id FROM workspace_answers a JOIN workspace_comments c ON c.id=a.id WHERE c.actor='commander' ORDER BY c.sequence",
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
        "SELECT c.id,c.body,p.deadline,c.recorded_at,CAST(strftime('%s',p.deadline) AS INTEGER)<CAST(strftime('%s','now') AS INTEGER) FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE p.resolution IS NULL ORDER BY p.deadline",
    )?;
    let rows: Vec<(String, String, String, String, bool)> = q
        .query_map([], |row| {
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
        completed,
        blocked,
        decisions,
        promises,
        migrated,
        overdue,
    })
}

fn section(name: &str, items: &[String]) -> String {
    if items.is_empty() {
        format!("{name}\n- 창 안 없음")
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

/// One next-time proposal line from last cycle results; settings change only through `retro`.
fn propose(s: &Settings, r: &Retrospective) -> String {
    let clock = format!("{:02}:{:02}", s.hour, s.minute);
    let shorter = (s.period_hours / 2).max(MIN_PERIOD);
    let longer = (s.period_hours * 2).min(MAX_PERIOD);
    if r.overdue > 0 || r.blocked.len() > 2 {
        format!(
            "다음 회고는 {clock}(KST)로 유지하고 주기를 {shorter}시간으로 단축하는 것을 제안합니다(막힌 일 {}건, 연체 약속 {}건).",
            r.blocked.len(),
            r.overdue
        )
    } else if r.completed.is_empty() && r.blocked.is_empty() && r.decisions.is_empty() {
        format!(
            "다음 회고는 {clock}(KST)로 유지하고 주기를 {longer}시간으로 늘리는 것을 제안합니다(창 안에 기록 없음)."
        )
    } else {
        format!(
            "다음 회고는 {clock}(KST)로 유지하고 주기를 {}시간으로 유지하는 것을 제안합니다.",
            s.period_hours
        )
    }
}

fn retro_id(window_end: &str) -> String {
    format!("retro-{}", window_end.replace(['-', ':', 'T', 'Z'], ""))
}

fn post(db: &Connection, key: &str, thread: &str, body: &str, at: &str) -> Result<()> {
    let request = Request {
        key: key.into(),
        actor: "controller".into(),
        acting: None,
        command: Command::Comment {
            thread: thread.into(),
            body: body.into(),
            images: None,
            in_reply_to: None,
            outcome: None,
            reason: None,
            report: None,
        },
    };
    operations::append_comment(db, &request, thread, body, at)?;
    Ok(())
}

/// The retro's "decide together" ask is a level-0 decision, not prose. Unlike
/// the `Question` command path, this writes without the `manage` guard and
/// without the option/consumer checks; the body is internally built above, so
/// those checks would only restate construction, and the basis is the current
/// one read at write time. The id is the paired comment's id, as in the normal
/// path, and a duplicate is an error (not IGNORE): `due()` already prevents a
/// second tick, so a duplicate means the basis moved under a retry.
fn ask(db: &Connection, key: &str, thread: &str, body: &str, at: &str) -> Result<()> {
    let basis = threads::basis(db, thread)?;
    let question = Question {
        id: key.into(),
        thread: thread.into(),
        actor: "controller".into(),
        basis: basis.clone(),
        response_basis: basis,
        body: body.into(),
        options: vec![],
        respondent: "commander".into(),
        affects: vec![],
        supersedes: None,
        recorded_at: at.into(),
    };
    let doc = serde_json::to_value(question)?;
    db.execute(
        "INSERT INTO workspace_questions(id,thread,supersedes,document) VALUES(?1,?2,NULL,?3)",
        params![key, thread, doc.to_string()],
    )?;
    Ok(())
}

/// The controller's one periodic check: every `period_hours` after the last
/// window end, or at the scheduled KST time for the first retro, write one
/// retro post-it on the board. Nothing is written unless it is due.
pub fn tick(root: &Path) -> Result<Option<Duration>> {
    let path = root.join("journal.sqlite3");
    let needs_install = {
        let db = crate::storage::read_database(&path)?;
        last_end(&db)? == 0 && install_unix(&db)? == 0
    };
    if needs_install {
        let mut conn = crate::storage::database(&path)?;
        let tx = crate::journal::store::begin(&mut conn)?;
        if last_end(&tx)? == 0 && install_unix(&tx)? == 0 {
            let now: i64 =
                tx.query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |row| {
                    row.get(0)
                })?;
            store(&tx, INSTALL_KEY, u64::try_from(now).unwrap_or(0))?;
        }
        tx.commit()?;
        return Ok(Some(Duration::from_secs(60)));
    }
    let window = {
        let db = crate::storage::read_database(&path)?;
        due(&db)?
    };
    let Some((start, end)) = window else {
        return Ok(Some(Duration::from_secs(60)));
    };
    let mut conn = crate::storage::database(&path)?;
    let tx = crate::journal::store::begin(&mut conn)?;
    // Re-read inside the write lock so two ticks cannot post twice.
    if due(&tx)?.is_none() {
        tx.commit()?;
        return Ok(Some(Duration::from_secs(60)));
    }
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    let id = retro_id(&end);
    let thread = format!("{id}-thread");
    let s = settings(&tx)?;
    let r = collect(&tx, &start, &end)?;
    let proposal = propose(&s, &r);
    let body = format!(
        "회고 {start} ~ {end}(UTC) · 매일 {:02}:{:02}(KST) 주기 {}시간\n{}\n{}\n{}\n{}\n{}\n비고: 레거시에서 옮긴 것은 아직 원장이 없어 이름에 레거시/legacy가 있는 창 안 활동 작업만 추립니다.",
        s.hour,
        s.minute,
        s.period_hours,
        section("끝난 일", &r.completed),
        section("막힌 일", &r.blocked),
        section("사령관 결정", &r.decisions),
        section("열린 약속 (현재 열린 것)", &r.promises),
        section("레거시에서 옮긴 것", &r.migrated),
    );
    let wip_limit = super::wip::limit(&tx)?;
    let wip_open = super::wip::open_count(&tx)?;
    let goals = format!(
        "목표·실험 정하기: 열린 목표 {wip_open} / 상한 {wip_limit}. 이 대화에서 다음 목표와 실험을 함께 정해주세요. 새 목표는 WIP 상한 안에서만 열립니다.\n{proposal}",
    );
    tx.execute(
        "INSERT OR IGNORE INTO workspace_threads(id,target_key,target,revision,generation,session) VALUES (?1,'main',?2,1,1,NULL)",
        params![thread, serde_json::to_string(&Target::Main)?],
    )?;
    super::threads::initial_route(&tx, &thread, None)?;
    // Capture like a workspace command would, but isolated: a capture failure
    // must not lose the retro post, mirroring `outbox::finish`.
    let push_before = super::push::outbox::before(&tx, root).ok();
    post(&tx, &format!("{id}-body"), &thread, &body, &at)?;
    post(&tx, &format!("{id}-goals"), &thread, &goals, &at)?;
    ask(&tx, &format!("{id}-goals"), &thread, &goals, &at)?;
    if let Some(before) = push_before {
        let _ = tx.execute_batch("SAVEPOINT retro_push_capture");
        match super::push::outbox::after(&tx, root, before, &id, &at) {
            Ok(()) => {}
            Err(_) => {
                let _ = tx.execute_batch("ROLLBACK TO retro_push_capture");
            }
        }
        let _ = tx.execute_batch("RELEASE retro_push_capture");
    }
    tx.execute(
        "INSERT OR IGNORE INTO workspace_retros(id,thread,window_start,window_end,next_proposal,created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![id, thread, start, end, proposal, at],
    )?;
    tx.commit()?;
    Ok(None)
}
