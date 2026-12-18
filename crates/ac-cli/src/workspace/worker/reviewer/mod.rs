//! One ac-owned non-interactive reviewer run: select, execute, validate, record.
use super::{Result, client};
use crate::{storage::digest, workspace::types::Comment};
use check::Args;
use record::record_json;
use serde_json::{Value, json};
use std::path::Path;

mod check;
mod execute;
mod ledger;
mod output;
mod prepare;
mod record;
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

fn resume_publish(
    args: &Args,
    stored: ledger::Stored,
    result: &str,
    proposal_info: Option<&Value>,
) -> Result<()> {
    let saved = stored.record;
    let mut ready = saved.clone();
    ready.status = "posting".into();
    let (mut ready, bodies) = record::render_success(&ready, result)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    ready.status = "succeeded".into();
    ready.result_sha256 = Some(digest(result.as_bytes()));
    ready.result_bytes = Some(result.len() as u64);
    ready.result_parts = Some(bodies.len() as u64);
    let (mut posted, mut first) = (
        stored.posted,
        if stored.posted > 0 {
            Some(saved.id.clone())
        } else {
            None
        },
    );
    for (index, body) in bodies.iter().enumerate() {
        let part = index as u64 + 1;
        if part <= posted {
            continue;
        }
        let key = if part == 1 {
            saved.id.clone()
        } else {
            format!("{}-p{part}", saved.id)
        };
        if let Err(error) = post_comment(&args.endpoint, &args.key, &args.thread, &key, body) {
            let mut failed = ready.clone();
            failed.status = "failed".into();
            failed.reason = Some(format!(
                "댓글 조각 {part}/{} 게시 실패: {error} (posted {posted})",
                bodies.len()
            ));
            failed.comment = first.clone();
            ledger::save(
                &args.store,
                &failed,
                Some(result),
                bodies.len() as u64,
                posted,
                stored.deadline,
            )?;
            emit(
                record_json(&failed, Some(result), context(&failed)),
                proposal_info,
            )?;
            return Err(failed.reason.unwrap_or_default().into());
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
            bodies.len() as u64,
            posted,
            stored.deadline,
        )?;
    }
    ready.comment = first;
    ledger::save(
        &args.store,
        &ready,
        Some(result),
        bodies.len() as u64,
        posted,
        stored.deadline,
    )?;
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
) -> Result<()> {
    let saved = &stored.record;
    if saved.thread != args.thread
        || saved.subject.as_deref() != Some(args.subject.as_str())
        || saved.prompt_sha256.as_deref() != Some(prompt_sha)
        || saved.critique_skill_sha256.as_deref() != Some(skill_sha)
        || saved.commit.as_deref() != Some(head)
    {
        return Err("같은 --id에 다른 thread/subject/prompt/commit을 재사용할 수 없음".into());
    }
    if saved.status == "succeeded" {
        emit(
            record_json(saved, stored.result.as_deref(), context(saved)),
            proposal_info,
        )?;
        return Ok(());
    }
    if saved.status == "started" {
        emit(record_json(saved, None, context(saved)), proposal_info)?;
        return Err("같은 --id 실행이 아직 진행 중이거나 기한 안에 결과를 남기지 못함".into());
    }
    if saved.status == "failed" && stored.result.is_some() && stored.posted < stored.parts {
        let result = stored.result.clone().unwrap_or_default();
        return resume_publish(args, stored, &result, proposal_info);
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

pub(crate) fn snapshot_records(
    root: &Path,
    comments: &[Comment],
    visible_threads: &[&str],
) -> Vec<RunRecord> {
    let ledger = ledger::list(root)
        .into_iter()
        .filter(|record| {
            visible_threads
                .iter()
                .any(|thread| *thread == record.thread)
        })
        .collect();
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
