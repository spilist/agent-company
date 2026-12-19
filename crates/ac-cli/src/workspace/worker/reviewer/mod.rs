use super::{Result, client};
use crate::workspace::types::Comment;
use check::{Args, now_ms};
use record::record_json;
use seen::{Reader, Seen, local_journal};
use serde_json::{Value, json};
use std::path::Path;

mod check;
mod execute;
mod ledger;
mod output;
mod prepare;
mod record;
mod seen;
#[cfg(test)]
mod tests;
pub(crate) use execute::run;
pub(crate) use record::RunRecord;

fn context(record: &RunRecord) -> String {
    format!(
        "reviewer-run:{} ({}/{})",
        record.id,
        record.agent.as_deref().unwrap_or("?"),
        record.model.as_deref().unwrap_or("?")
    )
}

fn emit(mut value: Value, proposal_info: Option<&Value>) -> Result<()> {
    if let Some(info) = proposal_info {
        value["proposal"] = info.clone();
    }
    value["receipt"] = if value["status"].as_str() == Some("succeeded") {
        value["comment"].clone()
    } else {
        Value::Null
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn post_comment(endpoint: &str, key: &Path, thread: &str, id: &str, body: &str) -> Result<()> {
    let request = json!({"key":id,"command":{"operation":"comment","thread":thread,"body":body}});
    let mut last = None;
    for _ in 0..2 {
        match client::json_call(endpoint, key, "commands", Some(&request)) {
            Ok(value) if value["result"]["comment"].as_str() == Some(id) => return Ok(()),
            Ok(value) => last = Some(format!("댓글 응답이 key {id}와 다름: {value}")),
            Err(error) => last = Some(error.to_string()),
        }
    }
    Err(last.unwrap_or_else(|| "댓글 게시 실패".into()).into())
}

fn fail(
    args: &Args,
    mut record: RunRecord,
    deadline: u64,
    reason: String,
    stderr: &str,
    proposal_info: Option<&Value>,
) -> Result<()> {
    record.status = if reason.contains("시간 제한") {
        "timeout".into()
    } else {
        "failed".into()
    };
    record.reason = Some(reason.clone());
    let body = record::failure_body(&record, stderr);
    let mut note = None;
    if let Err(error) = post_comment(&args.endpoint, &args.key, &args.thread, &record.id, &body) {
        record.reason = Some(format!("{reason}; 실패 댓글 기록 실패: {error}"));
        note = Some(error.to_string());
    } else {
        record.comment = Some(record.id.clone());
    }
    ledger::save(&args.store, &record, None, 0, 0, deadline)?;
    let context = context(&record);
    emit(record_json(&record, None, context), proposal_info)?;
    Err(note.unwrap_or(reason).into())
}

#[allow(clippy::too_many_arguments)]
fn publish_failed(
    args: &Args,
    mut failed: RunRecord,
    result: &str,
    parts: u64,
    posted: u64,
    deadline: u64,
    proposal_info: Option<&Value>,
    detail: String,
) -> Result<()> {
    failed.status = "failed".into();
    failed.reason = Some(detail.clone());
    failed.comment = None;
    let key = format!("{}-fail-{posted}-{}", failed.id, now_ms());
    let body = record::failure_body(&failed, "");
    match post_comment(&args.endpoint, &args.key, &args.thread, &key, &body) {
        Ok(()) => failed.comment = Some(key),
        Err(error) => {
            failed.reason = Some(format!("{detail}; 실패 댓글 기록 실패: {error}"));
        }
    }
    ledger::save(&args.store, &failed, Some(result), parts, posted, deadline)?;
    emit(
        record_json(&failed, Some(result), context(&failed)),
        proposal_info,
    )?;
    Err(failed.reason.unwrap_or(detail).into())
}

/// After claim_resume, an unreadable read-back must leave a retryable row instead of
/// holding a fresh posting lease that refuses the next retry until its deadline.
#[allow(clippy::too_many_arguments)]
fn release_unconfirmed(
    args: &Args,
    record: &RunRecord,
    result: &str,
    parts: u64,
    posted: u64,
    deadline: u64,
    reason: String,
) -> Result<()> {
    let mut failed = record.clone();
    failed.status = "failed".into();
    failed.reason = Some(reason.clone());
    failed.comment = None;
    failed.verified = false;
    ledger::save(&args.store, &failed, Some(result), parts, posted, deadline)?;
    Err(reason.into())
}

fn resume_publish(
    args: &Args,
    stored: ledger::Stored,
    result: &str,
    proposal_info: Option<&Value>,
    deadline: u64,
) -> Result<()> {
    let saved = stored.record.clone();
    let mut base = saved.clone();
    base.status = "succeeded".into();
    base.comment = Some(saved.id.clone());
    base.reason = None;
    let (mut ready, bodies) = record::render_success(&base, result)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let parts = bodies.len() as u64;
    let reader = Reader::open(args);
    for (index, body) in bodies.iter().enumerate() {
        let part = index as u64 + 1;
        let key = if part == 1 {
            saved.id.clone()
        } else {
            format!("{}-p{part}", saved.id)
        };
        match reader.seen(&key) {
            Seen::Body(existing) if existing == *body => {}
            Seen::Body(_) => {
                return publish_failed(
                    args,
                    ready.clone(),
                    result,
                    parts,
                    stored.posted,
                    deadline,
                    proposal_info,
                    record::INTEGRITY_REASON.into(),
                );
            }
            Seen::Unreadable => {
                return Err(format!(
                    "댓글 조각 {part}/{parts}를 {}에서 읽지 못해 확인하지 못함; 기록은 바꾸지 않았으니 다시 시도",
                    args.endpoint
                )
                .into());
            }
            Seen::Absent => {}
        }
    }
    if !ledger::claim_resume(&args.store, &stored, deadline)? {
        return Err("같은 --id의 다른 재시도가 이미 이 실행을 재개 중임".into());
    }
    let (mut posted, mut first) = (
        stored.posted.min(parts),
        if stored.posted > 0 {
            Some(saved.id.clone())
        } else {
            None
        },
    );
    for (index, body) in bodies.iter().enumerate() {
        let part = index as u64 + 1;
        let key = if part == 1 {
            saved.id.clone()
        } else {
            format!("{}-p{part}", saved.id)
        };
        if part <= posted {
            match reader.seen(&key) {
                Seen::Body(existing) if existing == *body => continue,
                Seen::Body(_) => {
                    return publish_failed(
                        args,
                        ready.clone(),
                        result,
                        parts,
                        posted,
                        deadline,
                        proposal_info,
                        format!("기존 댓글 조각 {part}/{parts} 내용이 다름"),
                    );
                }
                Seen::Unreadable => {
                    return release_unconfirmed(
                        args,
                        &saved,
                        result,
                        parts,
                        posted,
                        stored.deadline,
                        format!(
                            "댓글 조각 {part}/{parts}를 {}에서 읽지 못해 확인하지 못함",
                            args.endpoint
                        ),
                    );
                }
                Seen::Absent => {}
            }
            posted = part - 1;
            first = if posted > 0 {
                Some(saved.id.clone())
            } else {
                None
            };
        }
        if let Err(error) = post_comment(&args.endpoint, &args.key, &args.thread, &key, body) {
            return publish_failed(
                args,
                ready.clone(),
                result,
                parts,
                posted,
                deadline,
                proposal_info,
                format!("댓글 조각 {part}/{parts} 게시 실패: {error} (posted {posted})"),
            );
        }
        match Reader::open(args).seen(&key) {
            Seen::Body(seen) if seen == *body => {}
            Seen::Body(_) | Seen::Absent => {
                return publish_failed(
                    args,
                    ready.clone(),
                    result,
                    parts,
                    posted,
                    deadline,
                    proposal_info,
                    format!("댓글 조각 {part}/{parts} 게시 후 기록을 찾을 수 없음"),
                );
            }
            Seen::Unreadable => {
                return release_unconfirmed(
                    args,
                    &saved,
                    result,
                    parts,
                    posted,
                    stored.deadline,
                    format!(
                        "댓글 조각 {part}/{parts} 게시 후 {}에서 읽지 못해 확인하지 못함",
                        args.endpoint
                    ),
                );
            }
        }
        posted = part;
        if first.is_none() {
            first = Some(key);
        }
        let mut intermediate = ready.clone();
        intermediate.status = "posting".into();
        intermediate.comment = first.clone();
        ledger::save(
            &args.store,
            &intermediate,
            Some(result),
            parts,
            posted,
            deadline,
        )?;
    }
    ready.comment = first.or_else(|| Some(saved.id.clone()));
    ready.reason = None;
    ready.verified = true;
    if !local_journal(args) {
        let key = format!("{}-recovered-{}", ready.id, now_ms());
        let body = format!(
            "{}\n검토자 실행 재개 확인 `{}`",
            record::recovered_marker(&ready),
            ready.id
        );
        if let Err(error) = post_comment(&args.endpoint, &args.key, &args.thread, &key, &body) {
            return publish_failed(
                args,
                ready.clone(),
                result,
                parts,
                posted,
                deadline,
                proposal_info,
                format!("재개 확인 댓글 게시 실패: {error}"),
            );
        }
    }
    ledger::save(&args.store, &ready, Some(result), parts, posted, deadline)?;
    emit(
        record_json(&ready, Some(result), context(&ready)),
        proposal_info,
    )?;
    Ok(())
}

fn existing_id(
    args: &Args,
    stored: ledger::Stored,
    prompt_sha: &str,
    skill_sha: &str,
    head: &str,
    proposal_info: Option<&Value>,
    deadline: u64,
) -> Result<()> {
    let saved = &stored.record;
    let differs = |saved: Option<&str>, now: &str| saved.is_some_and(|saved| saved != now);
    if saved.thread != args.thread
        || differs(saved.subject.as_deref(), &args.subject)
        || differs(saved.prompt_sha256.as_deref(), prompt_sha)
        || differs(saved.critique_skill_sha256.as_deref(), skill_sha)
        || differs(saved.commit.as_deref(), head)
    {
        return Err("같은 --id에 다른 thread/subject/prompt/commit을 재사용할 수 없음".into());
    }
    if stored.integrity_failed {
        let mut failed = saved.clone();
        failed.comment = None;
        let key = format!("{}-fail-replay-{}", failed.id, now_ms());
        let body = record::failure_body(&failed, "");
        if let Err(error) = post_comment(&args.endpoint, &args.key, &args.thread, &key, &body) {
            failed.reason = Some(format!(
                "{}; 실패 댓글 기록 실패: {error}",
                failed.reason.as_deref().unwrap_or("결과 해시 불일치")
            ));
        } else {
            failed.comment = Some(key);
        }
        ledger::save(
            &args.store,
            &failed,
            None,
            stored.parts,
            stored.posted,
            stored.deadline,
        )?;
        emit(record_json(&failed, None, context(&failed)), proposal_info)?;
        return Err(failed
            .reason
            .unwrap_or_else(|| record::INTEGRITY_REASON.into())
            .into());
    }
    if saved.status == "succeeded" {
        let bodies = stored
            .result
            .as_deref()
            .and_then(|result| record::render_success(saved, result).ok())
            .map(|(_, bodies)| bodies);
        let reader = Reader::open(args);
        let verdict = bodies.as_ref().map(|bodies| {
            let mut unread = false;
            for (index, body) in bodies.iter().enumerate() {
                let key = if index == 0 {
                    saved.id.clone()
                } else {
                    format!("{}-p{}", saved.id, index + 1)
                };
                match reader.seen(&key) {
                    Seen::Body(seen) if seen == *body => {}
                    Seen::Body(_) | Seen::Absent => return Some(false),
                    Seen::Unreadable => unread = true,
                }
            }
            if unread { None } else { Some(true) }
        });
        if verdict == Some(None) {
            let mut unverified = saved.clone();
            unverified.verified = false;
            unverified.comment = None;
            emit(
                record_json(&unverified, stored.result.as_deref(), context(&unverified)),
                proposal_info,
            )?;
            return Err(format!(
                "게시된 검토 댓글을 {}에서 읽지 못해 확인하지 못함; 기록은 바꾸지 않았으니 다시 시도",
                args.endpoint
            )
            .into());
        }
        let intact = verdict == Some(Some(true));
        if !intact {
            let mut failed = saved.clone();
            failed.status = "failed".into();
            failed.reason = Some(record::INTEGRITY_REASON.into());
            failed.comment = None;
            failed.verified = false;
            let key = format!("{}-fail-replay-{}", failed.id, now_ms());
            let body = record::failure_body(&failed, "");
            if post_comment(&args.endpoint, &args.key, &args.thread, &key, &body).is_ok() {
                failed.comment = Some(key);
            }
            ledger::save(
                &args.store,
                &failed,
                stored.result.as_deref(),
                stored.parts,
                stored.posted,
                stored.deadline,
            )?;
            emit(
                record_json(&failed, stored.result.as_deref(), context(&failed)),
                proposal_info,
            )?;
            return Err(failed.reason.unwrap_or_default().into());
        }
        let mut display = saved.clone();
        display.verified = true;
        emit(
            record_json(&display, stored.result.as_deref(), context(&display)),
            proposal_info,
        )?;
        return Ok(());
    }
    if saved.status == "started" || saved.status == "posting" {
        emit(
            record_json(saved, stored.result.as_deref(), context(saved)),
            proposal_info,
        )?;
        return Err("같은 --id 실행이 아직 진행 중이거나 기한 안에 결과를 남기지 못함".into());
    }
    if saved.status == "failed"
        && saved.reason.as_deref() != Some(record::INTEGRITY_REASON)
        && stored.result.is_some()
        && stored.parts > 0
        && stored.posted <= stored.parts
    {
        let result = stored.result.clone().unwrap_or_default();
        return resume_publish(args, stored, &result, proposal_info, deadline);
    }
    emit(
        record_json(saved, stored.result.as_deref(), context(saved)),
        proposal_info,
    )?;
    Err(saved
        .reason
        .clone()
        .unwrap_or_else(|| "이전 실행이 실패 상태임".into())
        .into())
}

pub(crate) fn snapshot_for(
    root: &Path,
    comments: &[Comment],
    threads: &[super::super::board::ThreadView],
) -> Vec<RunRecord> {
    let visible: Vec<&str> = threads.iter().map(|t| t.thread.id.as_str()).collect();
    snapshot_records(root, comments, &visible)
}

pub(crate) fn snapshot_records(
    root: &Path,
    comments: &[Comment],
    visible_threads: &[&str],
) -> Vec<RunRecord> {
    let bodies: std::collections::HashMap<&str, &str> = comments
        .iter()
        .map(|comment| (comment.id.as_str(), comment.body.as_str()))
        .collect();
    let mut ledger: Vec<RunRecord> = ledger::list(root)
        .into_iter()
        .filter(|record| {
            visible_threads
                .iter()
                .any(|thread| *thread == record.thread)
        })
        .collect();
    for record in &mut ledger {
        if record.status != "succeeded" {
            continue;
        }
        let intact = ledger::get(root, &record.id)
            .ok()
            .flatten()
            .and_then(|stored| stored.result)
            .and_then(|result| {
                record::render_success(record, &result)
                    .ok()
                    .map(|(_, expected)| {
                        expected.iter().enumerate().all(|(index, body)| {
                            let key = if index == 0 {
                                record.id.clone()
                            } else {
                                format!("{}-p{}", record.id, index + 1)
                            };
                            bodies.get(key.as_str()) == Some(&body.as_str())
                        })
                    })
            })
            .unwrap_or(false);
        if !intact {
            record.status = "failed".into();
            record.reason = Some(record::INTEGRITY_REASON.into());
            record.comment = None;
        }
    }
    record::merge_records(ledger, comments, 50)
}

pub(crate) fn usage_records(root: &Path, since: u64, now: u64) -> Vec<Value> {
    ledger::list(root)
        .into_iter()
        .filter(|record| record.at >= since && record.at <= now)
        .take(100)
        .map(|record| serde_json::to_value(record).unwrap_or(Value::Null))
        .collect()
}

pub(crate) fn ledger_tag(root: &Path) -> String {
    ledger::tag(root)
}

pub(crate) fn worker_tag(root: &Path) -> String {
    format!("{}{}", super::machines::tag(root), ledger_tag(root))
}
