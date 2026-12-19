use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const PREFIX: &str = "<!-- ac-reviewer-run ";
pub(crate) const RECOVERED_PREFIX: &str = "<!-- ac-reviewer-recovered ";
pub(crate) const SUFFIX: &str = " -->";
pub(crate) const PART_PREFIX: &str = "<!-- ac-reviewer-part ";
pub(crate) const MAX_COMMENT: usize = 65536;
pub(crate) const INTEGRITY_REASON: &str =
    "기본 검토 댓글 또는 결과 조각을 찾을 수 없거나 내용이 다름";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tokens {
    #[serde(default)]
    pub input: Option<u64>,
    #[serde(default)]
    pub read: Option<u64>,
    #[serde(default)]
    pub write: Option<u64>,
    #[serde(default)]
    pub output: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct RunRecord {
    pub id: String,
    pub thread: String,
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critique_skill_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default)]
    pub tokens: Tokens,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_parts: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posted_by: Option<String>,
    #[serde(default)]
    pub verified: bool,
}

fn value(v: &Option<String>) -> &str {
    v.as_deref().unwrap_or("-")
}
fn number(v: Option<u64>) -> String {
    v.map_or_else(|| "-".into(), |n| n.to_string())
}
fn encoded(record: &RunRecord, prefix: &str) -> String {
    let json = serde_json::to_string(record)
        .unwrap_or_default()
        .replace("-->", "--\\u003e");
    format!("{prefix}{json}{SUFFIX}")
}
fn parsed(body: &str, prefix: &str) -> Option<RunRecord> {
    let line = body.lines().next()?.trim_end();
    let json = line.strip_prefix(prefix)?.strip_suffix(SUFFIX)?;
    let mut record: RunRecord = serde_json::from_str(json).ok()?;
    record.verified = false;
    Some(record)
}
pub(crate) fn marker(record: &RunRecord) -> String {
    encoded(record, PREFIX)
}
pub(crate) fn recovered_marker(record: &RunRecord) -> String {
    encoded(record, RECOVERED_PREFIX)
}
pub(crate) fn parse_marker(body: &str) -> Option<RunRecord> {
    parsed(body, PREFIX)
}
pub(crate) fn parse_recovered(body: &str) -> Option<RunRecord> {
    parsed(body, RECOVERED_PREFIX)
}
pub(crate) fn header(record: &RunRecord) -> String {
    format!(
        "검토자 실행 `{}` · 대원 {} · 프로필 {} · 제공자 {} · 계정 {} · 모델 {} · 세션 {} · 경로 {} · 커밋 {} · 대상 {} · {}ms · 토큰 input {} / read {} / write {} / output {} · 결과 {}바이트/{}조각",
        record.id,
        value(&record.agent),
        value(&record.profile),
        value(&record.provider),
        value(&record.account),
        value(&record.model),
        value(&record.session),
        value(&record.path),
        value(&record.commit),
        value(&record.subject),
        record
            .duration_ms
            .map_or_else(|| "-".into(), |n| n.to_string()),
        number(record.tokens.input),
        number(record.tokens.read),
        number(record.tokens.write),
        number(record.tokens.output),
        number(record.result_bytes),
        number(record.result_parts),
    )
}
pub(crate) fn failure_body(record: &RunRecord, stderr: &str) -> String {
    let mut rec = record.clone();
    rec.status = if record.status == "timeout" {
        "timeout".into()
    } else {
        "failed".into()
    };
    let m = marker(&rec);
    let h = format!(
        "**검토자 실행 실패** `{}` · 대원 {} · 프로필 {} · 제공자 {} · 계정 {} · 모델 {} · 세션 {} · 경로 {} · 커밋 {} · 대상 {} · 이유: {}",
        rec.id,
        value(&rec.agent),
        value(&rec.profile),
        value(&rec.provider),
        value(&rec.account),
        value(&rec.model),
        value(&rec.session),
        value(&rec.path),
        value(&rec.commit),
        value(&rec.subject),
        value(&rec.reason)
    );
    let text = truncate_utf8(stderr.trim(), 4000);
    if text.is_empty() {
        format!("{m}\n{h}")
    } else {
        format!("{m}\n{h}\n\n```\n{text}\n```")
    }
}
fn truncate_utf8(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut cut = max;
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    &text[..cut]
}
pub(crate) fn chunk_result(result: &str, first: usize, rest: usize) -> Result<Vec<String>, String> {
    if result.is_empty() || result.trim().is_empty() {
        return Err("검토자 결과가 비어 있음".into());
    }
    if first == 0 || rest == 0 {
        return Err("댓글 조각 용량이 없음".into());
    }
    let bytes = result.as_bytes();
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let cap = if chunks.is_empty() { first } else { rest };
        let mut end = (start + cap).min(bytes.len());
        while end > start && !result.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            return Err("UTF-8 경계를 넘는 조각 용량".into());
        }
        chunks.push(result[start..end].to_owned());
        start = end;
    }
    Ok(chunks)
}
pub(crate) fn render_success(
    record: &RunRecord,
    result: &str,
) -> Result<(RunRecord, Vec<String>), String> {
    const FIRST_RESERVE: usize = 8192;
    const PART_RESERVE: usize = 160;
    let mut rec = record.clone();
    rec.verified = false;
    rec.status = "succeeded".into();
    if rec.comment.is_none() {
        rec.comment = Some(rec.id.clone());
    }
    rec.reason = None;
    let computed = crate::storage::digest(result.as_bytes());
    if let Some(expected) = &rec.result_sha256
        && *expected != computed
    {
        return Err("저장된 결과 해시와 내용이 다름".into());
    }
    rec.result_sha256 = Some(computed);
    rec.result_bytes = Some(result.len() as u64);
    rec.tokens = record.tokens.clone();
    let chunks = chunk_result(
        result,
        MAX_COMMENT.saturating_sub(FIRST_RESERVE),
        MAX_COMMENT.saturating_sub(PART_RESERVE),
    )?;
    rec.result_parts = Some(chunks.len() as u64);
    let m = marker(&rec);
    let h = header(&rec);
    let prefix_len = m.len() + 1 + h.len() + 2;
    if prefix_len > FIRST_RESERVE {
        return Err("첫 댓글 머리글이 예약된 8KiB를 넘음".into());
    }
    let mut bodies = Vec::with_capacity(chunks.len());
    let first = format!("{m}\n{h}\n\n{}", chunks[0]);
    if first.len() > MAX_COMMENT {
        return Err("첫 댓글 본문이 64KiB를 넘음".into());
    }
    bodies.push(first);
    for (index, chunk) in chunks.iter().enumerate().skip(1) {
        let part = format!(
            "{PART_PREFIX}{} {}/{} -->\n{chunk}",
            rec.id,
            index + 1,
            chunks.len()
        );
        if part.len() > MAX_COMMENT {
            return Err("댓글 조각이 64KiB를 넘음".into());
        }
        bodies.push(part);
    }
    Ok((rec, bodies))
}
pub(crate) fn merge_records(
    ledger: Vec<RunRecord>,
    comments: &[super::super::super::types::Comment],
    limit: usize,
) -> Vec<RunRecord> {
    let entries: Vec<(&str, &str, &str, &str)> = comments
        .iter()
        .map(|c| {
            (
                c.id.as_str(),
                c.thread.as_str(),
                c.actor.as_str(),
                c.body.as_str(),
            )
        })
        .collect();
    merge_entries(ledger, &entries, limit)
}

pub(crate) fn merge_entries(
    ledger: Vec<RunRecord>,
    entries: &[(&str, &str, &str, &str)],
    limit: usize,
) -> Vec<RunRecord> {
    use std::collections::{HashMap, HashSet};
    let mut by_id: HashMap<String, RunRecord> = HashMap::new();
    for mut record in ledger {
        record.verified = record.reason.as_deref() != Some(INTEGRITY_REASON);
        by_id.insert(record.id.clone(), record);
    }
    let from_ledger: HashSet<String> = by_id.keys().cloned().collect();
    let bodies: HashMap<&str, &str> = entries
        .iter()
        .map(|(id, _, _, body)| (*id, *body))
        .collect();
    let present: HashSet<String> = entries.iter().map(|(id, ..)| (*id).to_owned()).collect();
    let mut marker_raw: HashMap<String, RunRecord> = HashMap::new();
    let mut failed: HashSet<String> = HashSet::new();
    for (id, thread, actor, body) in entries {
        let recovered = parse_recovered(body).is_some();
        let marker = if recovered {
            parse_recovered(body)
        } else {
            parse_marker(body)
        };
        if let Some(mut parsed) = marker {
            let raw = parsed.clone();
            if parsed.comment.is_none() {
                parsed.comment = Some((*id).to_owned());
            }
            parsed.thread = (*thread).to_owned();
            parsed.posted_by = Some((*actor).to_owned());
            parsed.verified = false;
            if from_ledger.contains(&parsed.id) {
                if let Some(saved) = by_id.get(&parsed.id) {
                    let mut merged = saved.clone();
                    merged.posted_by = parsed.posted_by;
                    if merged.comment.is_none() {
                        merged.comment = parsed.comment;
                    }
                    by_id.insert(parsed.id.clone(), merged);
                }
                continue;
            }
            if parsed.status == "failed" || parsed.status == "timeout" {
                failed.insert(parsed.id.clone());
                marker_raw.insert(parsed.id.clone(), raw);
                by_id.insert(parsed.id.clone(), parsed);
            } else if parsed.status == "succeeded" && recovered && failed.contains(&parsed.id) {
                marker_raw.insert(parsed.id.clone(), raw);
                by_id.insert(parsed.id.clone(), parsed);
            } else if parsed.status == "succeeded" && !failed.contains(&parsed.id) {
                marker_raw.insert(parsed.id.clone(), raw);
                by_id.insert(parsed.id.clone(), parsed);
            }
        }
    }
    for (id, success) in marker_raw {
        if from_ledger.contains(&id) || success.status != "succeeded" {
            continue;
        }
        let parts = success.result_parts.unwrap_or(1);
        let main = success.comment.clone().unwrap_or_else(|| id.clone());
        let mut rebuilt = String::new();
        let mut complete = true;
        if let Some(body) = bodies.get(main.as_str()) {
            if let Some((_, chunk)) = body.split_once("\n\n") {
                rebuilt.push_str(chunk);
            } else {
                complete = false;
            }
        } else {
            complete = false;
        }
        for part in 2..=parts {
            let key = format!("{main}-p{part}");
            if let Some(body) = bodies.get(key.as_str()) {
                if let Some((_, chunk)) = body.split_once('\n') {
                    rebuilt.push_str(chunk);
                } else {
                    complete = false;
                }
            } else {
                complete = false;
            }
        }
        let intact = complete
            && render_success(&success, &rebuilt)
                .ok()
                .is_some_and(|(_, expected)| {
                    expected.len() == parts as usize
                        && expected.iter().enumerate().all(|(index, body)| {
                            let key = if index == 0 {
                                main.clone()
                            } else {
                                format!("{main}-p{}", index + 1)
                            };
                            bodies.get(key.as_str()) == Some(&body.as_str())
                        })
                });
        if !intact {
            let mut failed_record = success;
            failed_record.status = "failed".into();
            failed_record.reason = Some("결과 조각 누락 또는 내용 다름".into());
            failed_record.verified = false;
            by_id.insert(id, failed_record);
        }
    }
    let mut records: Vec<RunRecord> = by_id.into_values().collect();
    for rec in &mut records {
        if rec.verified && rec.status == "succeeded" {
            let main_missing = rec
                .comment
                .as_ref()
                .is_none_or(|main| !present.contains(main));
            let parts_missing = rec.result_parts.is_some_and(|parts| {
                rec.comment.as_ref().is_some_and(|main| {
                    (2..=parts).any(|i| !present.contains(&format!("{main}-p{i}")))
                })
            });
            if main_missing || parts_missing {
                rec.status = "failed".into();
                rec.reason = Some(if main_missing {
                    "기본 검토 댓글 누락".into()
                } else {
                    "결과 조각 누락".into()
                });
                rec.verified = false;
            }
        }
    }
    records.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
    records.truncate(limit);
    records
}

pub(crate) fn record_json(record: &RunRecord, result: Option<&str>, context: String) -> Value {
    let mut out = serde_json::to_value(record).unwrap_or(Value::Null);
    out["context"] = Value::String(context);
    if let Some(result) = result {
        out["result"] = Value::String(result.to_owned());
    }
    out["receipt"] = if record.status == "succeeded" {
        record.comment.clone().map_or(Value::Null, Value::String)
    } else {
        Value::Null
    };
    out
}
