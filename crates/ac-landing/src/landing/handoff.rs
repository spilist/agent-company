use super::{
    Application, Result, Work, generated,
    queue::{Scope, scope},
    repair,
};
use crate::{
    journal::{self, Evidence, Expected, Verdict},
    lifecycle, repositories, storage,
    types::{Command, Request},
    worker::{handoff_branch, holdings, resume, this_machine::now_ms},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

struct Due {
    work: Work,
    expected: Expected,
    comment: String,
    body: String,
    reporter: String,
    grace: u64,
}

fn progressing(db: &Connection, work: &Work) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2 AND status IN ('active','done'))
             OR EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1)",
        params![work.task, work.report],
        |r| r.get(0),
    )?)
}

type Holders = [holdings::HeldSince];

fn starting(id: &str, holders: Option<&Holders>) -> bool {
    holders.is_none_or(|holders| {
        holders
            .iter()
            .any(|(holder, _, _)| holder.starts_with(&holdings::prefix(id)))
    })
}

fn restarting(id: &str, holders: Option<&Holders>) -> bool {
    let now = now_ms();
    holders.is_some_and(|holders| {
        holders.iter().any(|(holder, _, began)| {
            holder.starts_with(&holdings::prefix(id))
                && began.is_some_and(|began| {
                    let began = began.max(0).unsigned_abs().saturating_mul(1000);
                    began <= now + generated::restarting_ms()
                        && generated::is_restarting(Some(now.saturating_sub(began)))
                })
        })
    })
}

fn held(id: &str, task: &Value, holders: Option<&Holders>) -> bool {
    let owner = task["sorties"]
        .as_array()
        .and_then(|sorties| sorties.iter().find(|s| s["id"] == task["current_sortie"]))
        .and_then(|s| s["owner"].as_str());
    holders.is_none_or(|holders| {
        holders.iter().any(|(holder, held_task, _)| {
            held_task.as_deref() == Some(id) || owner == Some(holder.as_str())
        })
    })
}

fn due(
    db: &Connection,
    task: &Value,
    scope: &Scope,
    holders: Option<&Holders>,
) -> Result<Option<Due>> {
    if repositories::task_repository(db, task).ok().as_ref() != Some(&scope.slug) {
        return Ok(None);
    }
    let (Some(id), Some(report)) = (task["id"].as_str(), task["latest_report"].as_str()) else {
        return Ok(None);
    };
    let Some(commit) = task["reports"].as_array().and_then(|reports| {
        reports
            .iter()
            .find(|r| r["id"] == report && r["outcome"] == "delivered")
            .and_then(|r| r["commit"].as_str())
    }) else {
        return Ok(None);
    };
    let work = Work {
        task: id.into(),
        report: report.into(),
        commit: commit.into(),
    };
    let requested: Option<(String, String, i64)> = db
        .query_row(
            "SELECT id, body, CAST(round((julianday('now') - julianday(recorded_at)) * 86400000.0) AS INTEGER)
             FROM workspace_comments WHERE id IN (?1, ?2) AND thread=?3 ORDER BY sequence LIMIT 1",
            params![resume::repair_key(id, report), repair::limit_key(id, report), id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let age = requested
        .as_ref()
        .map_or(0, |(_, _, age)| u64::try_from(*age).unwrap_or(0));
    let grace = generated::repair_grace_ms(starting(id, holders), held(id, task, holders));
    if !generated::repair_handoff(
        task["state"]["phase"] == "reported",
        requested.is_some(),
        progressing(db, &work)?,
        restarting(id, holders),
        grace,
        age,
    ) {
        return Ok(None);
    }
    let state = &task["state"];
    let number = |value: &Value| value.as_u64().ok_or("Task state is incomplete");
    let expected = Expected {
        mission_revision: number(
            &task["revisions"]
                .as_array()
                .and_then(|r| r.last())
                .ok_or("Task has no revision")?["mission_revision"],
        )?,
        revision: number(&state["revision"])?,
        generation: number(&state["generation"])?,
    };
    let (comment, body, _) = requested.ok_or("Repair request vanished")?;
    let reporter = task["reports"]
        .as_array()
        .and_then(|reports| reports.iter().find(|r| r["id"] == report))
        .and_then(|r| r["actor"].as_str())
        .unwrap_or("NAME")
        .to_owned();
    Ok(Some(Due {
        work,
        expected,
        comment,
        body,
        reporter,
        grace,
    }))
}

fn request(key: String, main: &str, command: Command) -> Request {
    Request {
        key,
        actor: main.into(),
        acting: None,
        command,
    }
}

enum Reach {
    Named,
    ById,
    Absent,
    Unknown(String),
}

fn git(checkout: &Path, args: &[&str]) -> Option<String> {
    let output = crate::slots::git::command(checkout)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn reach(
    checkout: &Path,
    fetched: &std::result::Result<(), String>,
    branch: &str,
    commit: &str,
) -> Reach {
    if let Err(error) = fetched {
        return Reach::Unknown(format!("origin의 인계 참조를 가져오지 못했습니다: {error}"));
    }
    let tip = git(
        checkout,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/remotes/origin/{branch}^{{commit}}"),
        ],
    );
    if tip.as_deref() == Some(commit) {
        return Reach::Named;
    }
    if git(
        checkout,
        &["cat-file", "-e", &format!("{commit}^{{commit}}")],
    )
    .is_none()
    {
        return Reach::Absent;
    }
    match git(
        checkout,
        &[
            "for-each-ref",
            "--contains",
            commit,
            "--format=%(refname)",
            "refs/remotes/origin/worker/",
        ],
    ) {
        Some(refs) if !refs.is_empty() => Reach::ById,
        Some(_) => Reach::Absent,
        None => Reach::Unknown("origin 인계 참조에 이 커밋이 있는지 읽지 못했습니다".into()),
    }
}

fn reach_observation(reach: &Reach, branch: &str) -> String {
    match reach {
        Reach::Named => format!("origin's {branch} pointed at it"),
        Reach::ById => {
            format!("origin's {branch} did not hold it; another origin worker ref contained it")
        }
        Reach::Absent => "no freshly fetched origin worker ref contained it".into(),
        Reach::Unknown(why) => format!("origin unchecked: {why}"),
    }
}

fn start_text(reach: &Reach, commit: &str, branch: &str, reporter: &str) -> String {
    match reach {
        Reach::Named => format!(
            "체크포인트 커밋 {commit}에서 시작하세요 (`git fetch origin {commit}`; origin의 이 과업 인계 참조 `{branch}`가 이 커밋을 가리킵니다)."
        ),
        Reach::ById => format!(
            "체크포인트 커밋 {commit}에서 시작하세요 (`git fetch origin {commit}`). origin의 이 과업 인계 참조 `{branch}`는 이 커밋을 가리키지 않으니 그 참조에서 시작하지 마세요."
        ),
        Reach::Absent => format!(
            "체크포인트 커밋 {commit}은 방금 가져온 origin의 어느 대원 인계 참조에도 없습니다(이 과업 인계 참조 `{branch}` 포함). 보고한 대원 {reporter}의 기기에만 남았을 수 있으니 `git fetch origin {commit}`가 실패하면 현재 main에서 수리 요청을 근거로 다시 만드세요."
        ),
        Reach::Unknown(why) => format!(
            "체크포인트 커밋 {commit}에서 시작하세요 (`git fetch origin {commit}`). origin에 있는지 확인하지 못했습니다: {why}. 이 과업 인계 참조 `{branch}`도 확인되지 않았습니다."
        ),
    }
}

fn hand_off(db: &Connection, app: Application, main: &str, due: &Due, reach: &Reach) -> Result<()> {
    let work = &due.work;
    let mut routes = Vec::new();
    {
        let mut rows = db.prepare(
            "SELECT id, session, generation FROM workspace_threads
             WHERE target_key=?1 AND session IS NOT NULL
               AND (session IS NOT ?2 OR route_role IS NOT 'main')",
        )?;
        for row in rows.query_map(params![format!("task:{}", work.task), main], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })? {
            routes.push(row?);
        }
    }
    for (thread, session, generation) in routes {
        let digest = storage::digest(format!("{thread}:{generation}").as_bytes());
        let command = Command::ReturnThread {
            thread,
            generation: u64::try_from(generation)?,
            session,
            peer_recall: None,
        };
        repair::submit(
            db,
            app,
            &request(
                format!("landing-handoff-route-{}", &digest[..32]),
                main,
                command,
            ),
        )?;
    }
    let branch = handoff_branch(&due.reporter, &work.task);
    let summary = format!(
        "착륙이 수리를 요청한 뒤 {wait} 동안 이어받은 대원이 없어 과업을 다시 엽니다. {start} 수리 요청: {body}",
        start = start_text(reach, &work.commit, &branch, &due.reporter),
        wait = if due.grace >= 3_600_000 {
            format!("{}시간", due.grace / 3_600_000)
        } else {
            format!("{}분", due.grace / 60_000)
        },
        body = due.body,
    );
    let command = Command::Assess {
        task: work.task.clone(),
        expected: due.expected,
        report: work.report.clone(),
        verdict: Verdict::Reject,
        summary,
        evidence: vec![
            Evidence {
                reference: format!("comment {}", due.comment),
                observation: "The landing queue requested this repair and no worker resumed it within the grace."
                    .into(),
            },
            Evidence {
                reference: format!("commit {}", work.commit),
                observation: format!(
                    "Checkpoint of report {}; at handoff {}.",
                    work.report,
                    reach_observation(reach, &branch)
                ),
            },
        ],
    };
    let digest = storage::digest(format!("{}:{}", work.task, work.report).as_bytes());
    repair::submit(
        db,
        app,
        &request(format!("landing-handoff-{}", &digest[..32]), main, command),
    )
}

type Reaches = std::collections::BTreeMap<String, Reach>;

fn candidates(
    db: &Connection,
    scope: &Scope,
    holders: Option<&Holders>,
) -> Result<(Vec<Due>, Vec<String>)> {
    let mut found = Vec::new();
    let mut reasons = Vec::new();
    let mut rows = db.prepare(
        "SELECT document FROM tasks WHERE json_extract(document,'$.state.phase')='reported'",
    )?;
    for row in rows.query_map([], |r| r.get::<_, String>(0))? {
        let task: Value = serde_json::from_str(&row?)?;
        match due(db, &task, scope, holders) {
            Ok(Some(item)) => found.push(item),
            Ok(None) => (),
            Err(error) => reasons.push(format!(
                "Repair handoff of task {} held. {error}",
                task["id"].as_str().unwrap_or("unknown")
            )),
        }
    }
    Ok((found, reasons))
}

fn observe(db: &Connection, scope: &Scope, holders: Option<&Holders>) -> Result<Reaches> {
    let (found, _) = candidates(db, scope, holders)?;
    if found.is_empty() {
        return Ok(Reaches::new());
    }
    let fetched = super::checkout::fetch_worker_refs(&scope.checkout, Duration::from_secs(10))
        .map_err(|error| error.to_string());
    Ok(found
        .into_iter()
        .map(|Due { work, reporter, .. }| {
            let branch = handoff_branch(&reporter, &work.task);
            let reach = reach(&scope.checkout, &fetched, &branch, &work.commit);
            (work.report, reach)
        })
        .collect())
}

pub(super) fn pass(
    app: Application,
    main: &str,
    holders: &dyn Fn() -> Result<Vec<holdings::HeldSince>>,
) -> Vec<String> {
    let settled = (|| {
        let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
        if !lifecycle::officer_is(&db, main)? {
            return Ok(Vec::new());
        }
        let scope = scope(&db)?;
        settle(app, &mut db, main, &scope, holders)
    })();
    settled.unwrap_or_else(|error| vec![format!("Repair handoff held. {error}")])
}

pub fn settle(
    app: Application,
    db: &mut Connection,
    main: &str,
    scope: &Scope,
    holders: &dyn Fn() -> Result<Vec<holdings::HeldSince>>,
) -> Result<Vec<String>> {
    let reaches = observe(db, scope, holders().ok().as_deref())?;
    let _launch = holdings::serialize_launches(app.root)?;
    let mut held = Vec::new();
    let holders = holders()
        .map_err(|error| {
            held.push(format!(
                "Repair handoff waits three hours: worker holders unread. {error}"
            ));
        })
        .ok();
    let tx = journal::store::begin(db)?;
    if !lifecycle::officer_is(&tx, main)? {
        return Ok(Vec::new());
    }
    held.extend(run(&tx, app, main, scope, holders.as_deref(), &reaches)?);
    tx.commit()?;
    Ok(held)
}

fn run(
    db: &Connection,
    app: Application,
    main: &str,
    scope: &Scope,
    holders: Option<&Holders>,
    reaches: &Reaches,
) -> Result<Vec<String>> {
    let (found, mut reasons) = candidates(db, scope, holders)?;
    for item in found {
        let Some(reach) = reaches.get(&item.work.report) else {
            reasons.push(format!(
                "Repair handoff of report {} waits for the next pass: origin was not observed for it.",
                item.work.report
            ));
            continue;
        };
        db.execute_batch("SAVEPOINT landing_handoff")?;
        match hand_off(db, app, main, &item, reach) {
            Ok(()) => db.execute_batch("RELEASE landing_handoff")?,
            Err(error) => {
                db.execute_batch("ROLLBACK TO landing_handoff; RELEASE landing_handoff")?;
                reasons.push(format!(
                    "Repair handoff of report {} held. {error}",
                    item.work.report
                ));
            }
        }
    }
    Ok(reasons)
}
