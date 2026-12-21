//! Repair instructions, resume rounds and the red-main board reading.
use super::{Result, Work};
use crate::{
    storage,
    workspace::{
        drafts, operations,
        types::{Command, Level, Reading, Request},
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::Path;

const REPLAY: &str = "SELECT request,receipt FROM workspace_requests WHERE key=?1";

pub(super) fn submit(db: &Connection, root: &Path, request: &Request) -> Result<()> {
    let encoded = serde_json::to_string(request)?;
    if storage::replay::<Value>(db, REPLAY, &request.key, &encoded)?.is_some() {
        return Ok(());
    }
    record(db, root, request, &encoded)
}

fn record(db: &Connection, root: &Path, request: &Request, encoded: &str) -> Result<()> {
    let at: String = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })?;
    drafts::leave(db, request)?;
    let authority = operations::decision_authority(db, request)?;
    let result = operations::execute(db, root, request, &at, None)?;
    let receipt = json!({"key":request.key,"actor":request.actor,"boundary":"authenticated_workspace","authority":authority,"recorded_at":at,"result":result});
    db.execute(
        "INSERT INTO workspace_requests(key,request,receipt) VALUES(?1,?2,?3)",
        params![request.key, encoded, receipt.to_string()],
    )?;
    Ok(())
}

fn task_comment(key: String, main: &str, work: &Work, body: String) -> Request {
    Request {
        key,
        actor: main.into(),
        acting: None,
        command: Command::Comment {
            thread: work.task.clone(),
            body,
            images: None,
            image_releases: None,
            in_reply_to: None,
            request_reply: None,
            reply_digest: None,
            opinion_only: None,
            landing_review: None,
            outcome: None,
            reason: None,
            report: None,
        },
    }
}

fn comment_key(
    prefix: &str,
    db: &Connection,
    root: &Path,
    main: &str,
    work: &Work,
    body: String,
) -> Result<()> {
    let digest = storage::digest(format!("{}:{}", work.task, work.report).as_bytes());
    let request = task_comment(format!("{prefix}-{}", &digest[..32]), main, work, body);
    submit(db, root, &request)
}

pub(super) fn comment(
    db: &Connection,
    root: &Path,
    main: &str,
    work: &Work,
    body: String,
) -> Result<()> {
    comment_key("repair", db, root, main, work, body)
}

pub(super) fn progress(
    db: &Connection,
    root: &Path,
    main: &str,
    work: &Work,
) -> Result<Option<String>> {
    let status: Option<String> = db
        .query_row(
            "SELECT status FROM landing_progress WHERE task=?1 AND report=?2",
            [&work.task, &work.report],
            |r| r.get(0),
        )
        .optional()?;
    if status.as_deref() == Some("retry") {
        let requested: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE thread=?1 AND id IN (?2,?3))",
            params![
                work.task,
                crate::workspace::worker::resume::repair_key(&work.task, &work.report),
                limit_key(&work.task, &work.report)
            ],
            |r| r.get(0),
        )?;
        if !requested {
            let prefix = format!("보고 {}의 독립 검토 (", work.report);
            let review: Option<String> = db.query_row(
                "SELECT id FROM workspace_comments WHERE thread=?1 AND id GLOB 'landing-review-*'
                 AND json_type(source,'$.record.main') IS 'true' AND instr(body,?2)=1
                 ORDER BY sequence DESC LIMIT 1",
                params![work.task, prefix], |r| r.get(0),
            ).optional()?;
            let evidence = review.map_or_else(
                || "실패 원인은 확인되지 않았습니다.".to_owned(),
                |id| format!("독립 검토 댓글: {id}"),
            );
            limit_comment(
                db,
                root,
                main,
                work,
                format!(
                    "보고 {}의 착륙 재시도 기록(retry)에 수리 요청이 없어 지금부터 인수를 기다립니다. {evidence} 이전 커밋: {}",
                    work.report, work.commit
                ),
            )?;
        }
    }
    Ok(status)
}

pub(super) fn limit_key(task: &str, report: &str) -> String {
    let digest = storage::digest(format!("limit:{task}:{report}").as_bytes());
    format!("landing-limit-{}", &digest[..32])
}

pub(super) fn limit_comment(
    db: &Connection,
    root: &Path,
    main: &str,
    work: &Work,
    body: String,
) -> Result<()> {
    let key = limit_key(&work.task, &work.report);
    let said: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
        [&key],
        |r| r.get(0),
    )?;
    if said {
        return Ok(());
    }
    submit(db, root, &task_comment(key, main, work, body))
}

/// Record the independent review result on the task conversation exactly once per
/// report+commit+detail. The request key makes a repeat observation a replay.
pub(super) fn review_comment(
    db: &Connection,
    root: &Path,
    main: &str,
    work: &Work,
    observed: &Value,
) -> Result<()> {
    if let Some(text) = observed["review_request"].as_str() {
        let key = format!("review-needed-{}", storage::digest(text.as_bytes()));
        notice(db, work, key, text)?;
    }
    let detail = observed["review_detail"].as_str().unwrap_or("");
    if detail.is_empty() {
        return Ok(());
    }
    let review = observed["review"].as_str().unwrap_or("unknown");
    let body = format!("보고 {}의 독립 검토 ({review}): {detail}", work.report);
    let digest = storage::digest(
        format!(
            "review:{}:{}:{}:{}",
            work.task, work.report, work.commit, detail
        )
        .as_bytes(),
    );
    let key = format!("landing-review-{}", &digest[..32]);
    // Match the persisted original. Amendments are separate and stay in place.
    let original: Option<(String, bool)> = db
        .query_row(
            "SELECT actor, json_type(source,'$.record.main') IS 'true'
             FROM workspace_comments WHERE id=?1 AND thread=?2 AND body=?3",
            params![key, work.task, body],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let author = original.as_ref().map_or(main, |(actor, _)| actor.as_str());
    let mut request = task_comment(key, author, work, body);
    if let Command::Comment { landing_review, .. } = &mut request.command {
        *landing_review = Some(true);
    }
    let encoded = serde_json::to_string(&request)?;
    let receipt = storage::replay::<Value>(db, REPLAY, &request.key, &encoded)?;
    // Only a new request can write, always as the current main.
    match (original, receipt) {
        (None, None) => record(db, root, &request, &encoded),
        (Some((_, was_main)), Some(receipt))
            if super::generated::review_replay(
                was_main,
                receipt["boundary"] == "authenticated_workspace",
                receipt["actor"] == request.actor,
                receipt["key"] == request.key,
                receipt["result"]["comment"] == request.key,
                receipt["result"]["thread"] == work.task,
            ) =>
        {
            Ok(())
        }
        _ => Err(storage::DIFFERENT_INPUT.into()),
    }
}

pub(super) fn gate_retry(
    db: &Connection,
    root: &Path,
    main: &str,
    work: &Work,
    body: String,
    spent: String,
) -> Result<bool> {
    let digest = storage::digest(format!("{}:{}", work.task, work.report).as_bytes());
    let key = format!("repair-{}", &digest[..32]);
    let existing: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
        [&key],
        |r| r.get(0),
    )?;
    if existing {
        return Ok(false);
    }
    let attempts: i64 = db.query_row(
        "SELECT coalesce((SELECT attempts FROM landing_gate_retry WHERE task=?1 AND commit_oid=?2),0)",
        params![work.task, work.commit],
        |r| r.get(0),
    )?;
    let attempts = u64::try_from(attempts.max(0))?;
    if !crate::workspace::worker::generated::gate_retry_allowed(attempts) {
        limit_comment(db, root, main, work, spent)?;
        return Ok(false);
    }
    comment(db, root, main, work, body)?;
    db.execute(
        "INSERT INTO landing_gate_retry(task,commit_oid,attempts) VALUES(?1,?2,1)
         ON CONFLICT(task,commit_oid) DO UPDATE SET attempts=attempts+1",
        params![work.task, work.commit],
    )?;
    Ok(true)
}

fn needs_environment_repair(reason: &str) -> bool {
    reason.contains("environment")
        || reason.contains("descriptor")
        || reason.contains("tree pin")
        || reason.contains("predates")
}

pub(super) fn receipt_repair_message(
    db: &Connection,
    root: &Path,
    main: &str,
    task: &str,
    report: &str,
    commit: &str,
    reason: &str,
) -> Result<String> {
    if !needs_environment_repair(reason) {
        return Ok(format!("Report {report} not queued. {reason}"));
    }
    let work = Work {
        task: task.into(),
        report: report.into(),
        commit: commit.into(),
    };
    let text = format!(
        "보고 {report}의 검증 영수증이 보고의 예상 환경과 맞지 않습니다. 현재 환경에서 같은 커밋 {commit}을 `cargo xtask verify`로 다시 검증하고 새 보고로 남겨 주세요. ({reason})"
    );
    if receipt_retry(db, root, main, &work, text)? {
        Ok(format!(
            "Report {report} verification receipt repair requested for commit {commit}"
        ))
    } else {
        Ok(format!("Report {report} not queued. {reason}"))
    }
}

pub(super) fn receipt_retry(
    db: &Connection,
    root: &Path,
    main: &str,
    work: &Work,
    body: String,
) -> Result<bool> {
    let digest = storage::digest(format!("{}:{}", work.task, work.report).as_bytes());
    let key = format!("receipt-repair-{}", &digest[..32]);
    let existing: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
        [&key],
        |r| r.get(0),
    )?;
    if existing {
        return Ok(false);
    }
    let attempts: i64 = db.query_row(
        "SELECT coalesce((SELECT attempts FROM landing_receipt_retry WHERE task=?1 AND commit_oid=?2),0)",
        params![work.task, work.commit],
        |r| r.get(0),
    )?;
    let attempts = u64::try_from(attempts.max(0))?;
    if !crate::workspace::worker::generated::gate_retry_allowed(attempts) {
        return Ok(false);
    }
    comment_key("receipt-repair", db, root, main, work, body)?;
    db.execute(
        "INSERT INTO landing_receipt_retry(task,commit_oid,attempts) VALUES(?1,?2,1)
         ON CONFLICT(task,commit_oid) DO UPDATE SET attempts=attempts+1",
        params![work.task, work.commit],
    )?;
    Ok(true)
}

pub(super) fn rounds(db: &Connection, table: &str, task: &str) -> Result<u64> {
    Ok(db
        .query_row(
            &format!("SELECT rounds FROM {table} WHERE task=?1"),
            [task],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
        .map(|v| v.max(0) as u64)
        .unwrap_or(0))
}
pub(super) fn bump(db: &Connection, table: &str, task: &str) -> Result<u64> {
    let next = rounds(db, table, task)? + 1;
    db.execute(&format!("INSERT INTO {table}(task,rounds) VALUES(?1,?2) ON CONFLICT(task) DO UPDATE SET rounds=excluded.rounds"), params![task, next as i64])?;
    Ok(next)
}
pub(super) fn freeze(db: &Connection, root: &Path, main: &str, observed: &Value) -> Result<()> {
    let main_ci = observed["main_ci"].as_str().map(str::to_owned);
    let red = super::generated::main_red(&main_ci);
    let head = observed["main_head"].as_str().unwrap_or("unknown");
    let want: Option<String> = if red {
        Some(format!("merges frozen: main red at {head}"))
    } else {
        None
    };
    let have: Option<String> = db
        .query_row(
            "SELECT summary FROM workspace_readings WHERE source=?1 AND subject='red main'",
            [main],
            |r| r.get(0),
        )
        .optional()?;
    if have == want {
        return Ok(());
    }
    let readings = want
        .map(|summary| {
            vec![Reading {
                subject: "red main".into(),
                level: Level::Attention,
                summary,
            }]
        })
        .unwrap_or_default();
    let digest = storage::digest(format!("landing-freeze:{head}:{}", red).as_bytes());
    let request = Request {
        key: format!("landing-freeze-{}", &digest[..24]),
        actor: main.into(),
        acting: None,
        command: Command::Observe {
            edit_reading: None,
            valid_seconds: 3600,
            unknown_seconds: None,
            settle_seconds: None,
            readings,
        },
    };
    submit(db, root, &request)
}
pub(super) fn retry_body(
    work: &Work,
    observed: &Value,
    conflict_round: u64,
    review_round: u64,
) -> String {
    if observed["conflict"] == true {
        if let Some(base) = observed["base"]
            .as_str()
            .filter(|_| observed["action"] == "retry")
        {
            return format!(
                "Report {} conflicts with main {base} before publication. Resolve from local commit {} and repeat the queue handoff (attempt {conflict_round} of 3).",
                work.report, work.commit
            );
        }
        return format!(
            "보고 {}의 PR이 충돌합니다. 주인 사본 기준으로 해결해 주세요 (충돌 재개 {} of 3). 이전 커밋: {}",
            work.report, conflict_round, work.commit
        );
    }
    let review = observed["review"].as_str().unwrap_or("");
    if review == "blocker" {
        let detail = observed["review_detail"].as_str().unwrap_or("");
        let extra = if detail.is_empty() {
            String::new()
        } else {
            format!(" {detail}.")
        };
        return format!(
            "보고 {}의 독립 검토가 막았습니다.{extra} 요구사항 조건마다 diff와 검증 기록으로 관찰된 주장을 보여 주세요 (검토 고침 {} of 2). 이전 커밋: {}",
            work.report, review_round, work.commit
        );
    }
    let ci = observed["ci"].as_str().unwrap_or("");
    let rerun = match observed["rerun"].as_str() {
        None => "재실행하지 않았습니다",
        Some("failed") => "같은 트리 재실행을 요청하지 못했습니다",
        Some("unavailable") => "실행 식별자가 없어 같은 트리에서 재실행하지 못했습니다",
        Some("expired") => "같은 트리 재실행을 요청했지만 30분 안에 새 실행이 보이지 않았습니다",
        Some(_) => "실패한 작업을 같은 트리에서 한 번 재실행했지만 다시 실패했습니다",
    };
    if matches!(ci, "cancelled" | "startup_failure" | "timed_out") {
        let run = observed["run_id"].as_str().unwrap_or("unknown");
        return format!(
            "보고 {}의 실행 {}에서 러너/설치 등 인프라 실패가 있었습니다. {rerun}. 이전 커밋: {}",
            work.report, run, work.commit
        );
    }
    let run = observed["run_id"].as_str().unwrap_or("unknown");
    let jobs = observed["failed_jobs"]
        .as_array()
        .map(|v| {
            v.iter()
                .filter_map(|j| j.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "실패한 시험 이름을 확인해 주세요".into());
    format!(
        "보고 {}의 실행 {}에서 시험 실패: {}. {rerun}. 이전 커밋: {}",
        work.report, run, jobs, work.commit
    )
}

pub(super) fn limit_body(work: &Work, observed: &Value) -> String {
    if observed["conflict"] == true {
        return format!(
            "보고 {}의 PR이 다시 충돌했지만 자동 충돌 재개 한도(3회)를 이미 썼습니다. 주인 사본 기준으로 해결하거나, 같은 충돌이 되풀이되면 그 까닭을 메인에게 알려 주세요. 이전 커밋: {}",
            work.report, work.commit
        );
    }
    let detail = observed["review_detail"].as_str().unwrap_or("");
    let extra = if detail.is_empty() {
        String::new()
    } else {
        format!(" {detail}.")
    };
    format!(
        "보고 {}의 독립 검토가 다시 막았지만 자동 검토 고침 한도(2회)를 이미 썼습니다.{extra} 요구사항 조건마다 diff와 검증 기록으로 관찰된 주장을 보여 주거나, 막힌 까닭을 메인에게 알려 주세요. 이전 커밋: {}",
        work.report, work.commit
    )
}

pub(super) fn notice(db: &Connection, work: &Work, key: String, text: &str) -> Result<()> {
    let notice = task_comment(key, "controller", work, text.into());
    let at: String = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })?;
    operations::append_notice(db, &notice, &work.task, text, "report_notice", &at)?;
    Ok(())
}

#[cfg(test)]
#[path = "repair_tests.rs"]
mod tests;
