use super::{Connection, Result, Task};
use crate::journal::{Verdict, generated::Phase};
use crate::workspace::board::generated::{Effect, effect_seen, retro_action};
use std::collections::HashMap;

#[derive(Clone)]
pub(in crate::workspace) struct Record {
    pub effect: Effect,
    pub evidence: String,
    at: String,
    sequence: Option<i64>,
    pub actor: String,
}

impl Record {
    fn later_than(&self, other: &Record) -> Option<bool> {
        if self.at != other.at {
            return Some(self.at > other.at);
        }
        Some(self.sequence? > other.sequence?)
    }
}

fn effects(db: &Connection, tasks: &[&str]) -> Result<HashMap<String, Vec<Record>>> {
    let mut query = db.prepare(
        "SELECT COALESCE(a.body,c.body), COALESCE(a.recorded_at,c.recorded_at),
                CASE WHEN a.sequence IS NULL THEN c.sequence END, c.actor, c.thread,
                c.thread IN (SELECT thread FROM workspace_retros)
         FROM workspace_comments c
         LEFT JOIN workspace_amendments a ON a.comment=c.id AND a.sequence=
              (SELECT max(sequence) FROM workspace_amendments WHERE comment=c.id)
         WHERE (c.thread IN (SELECT thread FROM workspace_retros)
                OR c.thread IN (SELECT value FROM json_each(?1)))
           AND COALESCE(a.body,c.body) GLOB 'ac:effect:*'
         ORDER BY c.sequence",
    )?;
    let mut rows = query.query([serde_json::to_string(tasks)?])?;
    let mut found: HashMap<String, Vec<Record>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let body: String = row.get(0)?;
        let Some(rest) = body.strip_prefix("ac:effect:") else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let (Some(kind), Some(task)) = (words.next(), words.next()) else {
            continue;
        };
        let evidence = words.collect::<Vec<_>>().join(" ");
        if evidence.is_empty() {
            continue;
        }
        let effect = match kind {
            "improved" => Effect::Improved,
            "recurred" => Effect::Recurred,
            "not-yet" => Effect::NotYet,
            "stopped" => Effect::Stopped,
            _ => continue,
        };
        let on_retro: bool = row.get(5)?;
        let thread: String = row.get(4)?;
        if !on_retro && thread != task {
            continue;
        }
        found.entry(task.to_owned()).or_default().push(Record {
            effect,
            evidence,
            at: row.get(1)?,
            sequence: row.get(2)?,
            actor: row.get(3)?,
        });
    }
    Ok(found)
}

fn latest<'a>(all: &'a [Record], judge: &str) -> Option<&'a Record> {
    let own: Vec<&Record> = all
        .iter()
        .filter(|r| r.actor == "commander" || r.actor == judge)
        .collect();
    let mut top = own
        .iter()
        .filter(|r| !own.iter().any(|o| o.later_than(r) == Some(true)));
    let first = *top.next()?;
    top.all(|r| r.effect == first.effect).then_some(first)
}

pub(in crate::workspace) fn effect_of(
    db: &Connection,
    task: &Task,
    effects: &HashMap<String, Vec<Record>>,
    judge: &str,
) -> Result<(Effect, Option<Record>)> {
    let assessment = task.reports.last().and_then(|r| task.assessment_for(r));
    let (Some(a), Some(r)) = (
        assessment.filter(|a| a.verdict == Verdict::Accept),
        effects.get(&task.id).and_then(|all| latest(all, judge)),
    ) else {
        return Ok((Effect::Unobserved, None));
    };
    if r.at <= a.recorded_at {
        return Ok((Effect::Unobserved, None));
    }
    let compared: i64 = db.query_row(
        "SELECT count(*) FROM workspace_retros r
         JOIN workspace_retro_tasks listed ON listed.retro=r.id AND listed.task=?4
         WHERE r.created_at > max(?1, COALESCE(
             (SELECT min(json_extract(i.document,'$.recorded_at')) FROM workspace_interpretations i
              WHERE json_extract(i.document,'$.kind')='work' AND json_extract(i.document,'$.object')=?4
                AND i.thread IN (SELECT thread FROM workspace_retros)), ?1))
           AND (r.created_at < ?2 OR
             (r.created_at = ?2 AND (SELECT sequence FROM workspace_comments WHERE id=r.id||'-body') < ?3))",
        rusqlite::params![a.recorded_at, r.at, r.sequence, task.id],
        |row| row.get(0),
    )?;
    Ok((effect_seen(r.effect, compared > 1), Some(r.clone())))
}

pub(in crate::workspace) fn effect_label(effect: Effect) -> &'static str {
    match effect {
        Effect::Recurred => "재발",
        Effect::NotYet => "비교 기회 없음",
        Effect::Improved => "효과 확인",
        Effect::Stopped => "추적 중단",
        Effect::Unobserved => "효과 미확인",
    }
}

fn shown(effect: Effect, record: &Option<Record>) -> String {
    match record {
        Some(r) => {
            let evidence: String = r.evidence.chars().take(60).collect();
            let cut = if evidence.len() < r.evidence.len() {
                "…"
            } else {
                ""
            };
            format!(
                "{} · 근거 {evidence}{cut} ({})",
                effect_label(effect),
                r.actor
            )
        }
        None => effect_label(effect).to_owned(),
    }
}

pub(in crate::workspace) fn annotate(
    db: &Connection,
    journal: &crate::journal::types::Journal,
    goals: &mut [crate::workspace::board::Goal],
) -> Result<()> {
    let accepted = |t: &&Task| t.state.phase == Phase::Accepted;
    if !goals
        .iter()
        .flat_map(|g| &g.work)
        .any(|w| w.phase == Phase::Accepted)
    {
        return Ok(());
    }
    let linked: std::collections::HashSet<String> = db
        .prepare(
            "SELECT json_extract(i.document,'$.object') FROM workspace_retros r
             JOIN workspace_interpretations i ON i.thread=r.thread
             WHERE json_extract(i.document,'$.kind')='work'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if !journal
        .tasks
        .iter()
        .filter(accepted)
        .any(|t| linked.contains(&t.id))
    {
        return Ok(());
    }
    let ids: Vec<&str> = journal
        .tasks
        .iter()
        .filter(accepted)
        .map(|t| t.id.as_str())
        .collect();
    let effects = effects(db, &ids)?;
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    for task in journal.tasks.iter().filter(accepted) {
        if !linked.contains(&task.id) {
            continue;
        }
        let (effect, record) = effect_of(db, task, &effects, &mains.judge(task))?;
        for work in goals.iter_mut().flat_map(|g| g.work.iter_mut()) {
            if work.task == task.id {
                work.standing = format!("{} · {}", work.standing, shown(effect, &record));
            }
        }
    }
    Ok(())
}

const ROW_LIMIT: usize = 384;
const ACCEPTED_SLICE: usize = 768;
const UNFINISHED_SLICE: usize = 384;
const BODY_BUDGET: usize = 2048;

fn prefix_bytes(value: &str, max: usize) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if out.len() + ch.len_utf8() > max {
            break;
        }
        out.push(ch);
    }
    out
}

fn cut_bytes(value: &str, max: usize) -> String {
    if value.len() <= max {
        return value.to_owned();
    }
    const ELLIPSIS: &str = "…";
    if max < ELLIPSIS.len() {
        return prefix_bytes(value, max);
    }
    format!("{}{ELLIPSIS}", prefix_bytes(value, max - ELLIPSIS.len()))
}

fn compact_accepted(effect: Effect, record: &Option<Record>, budget: usize) -> String {
    let label = effect_label(effect);
    if budget <= label.len() {
        return prefix_bytes(label, budget);
    }
    let Some(r) = record else {
        return label.to_owned();
    };
    let prefix = format!("{label} · 근거 ");
    let fixed = prefix.len() + " (".len() + ")".len();
    if budget <= fixed {
        return label.to_owned();
    }
    let rest = budget - fixed;
    let actor_budget = rest.min(48);
    let evidence_budget = rest - actor_budget;
    let actor = cut_bytes(&r.actor, actor_budget);
    let evidence = cut_bytes(&r.evidence, evidence_budget);
    format!("{prefix}{evidence} ({actor})")
}

fn compact_row(task: &str, title: &str, phase: &str) -> String {
    let prefix = format!("\n- {task} · ");
    let suffix = format!(" · {phase}");
    let room = ROW_LIMIT.saturating_sub(prefix.len() + suffix.len());
    format!("{prefix}{}{suffix}", cut_bytes(title, room))
}

fn accepted_row(
    task: &Task,
    title: &str,
    owner: &str,
    judge: &str,
    report: Option<&crate::journal::types::Report>,
    assessment: Option<&crate::journal::types::Assessment>,
    effect: Effect,
    record: &Option<Record>,
) -> String {
    let full = {
        let phase = format!("과제 수락 · {}", shown(effect, record));
        let mut line = format!(
            "\n- {} · {title:.48} · {phase} · 담당 {owner} · 비교 요청 {judge}",
            task.id
        );
        if let Some(r) = report {
            line.push_str(&format!(" · 마지막 보고 {} ({})", r.id, r.actor));
            if let Some(a) = assessment {
                let verdict = match a.verdict {
                    Verdict::Accept => "수락",
                    Verdict::Reject => "반려",
                };
                line.push_str(&format!(" · {verdict} {}", a.id));
            }
        } else {
            line.push_str(" · 보고 미확인");
        }
        line
    };
    if full.len() <= ROW_LIMIT {
        return full;
    }
    let prefix = format!("\n- {} · 과제 수락 · ", task.id);
    let room = ROW_LIMIT.saturating_sub(prefix.len());
    format!("{prefix}{}", compact_accepted(effect, record, room))
}

fn open_row(
    task: &Task,
    title: &str,
    owner: &str,
    judge: &str,
    phase: &str,
    report: Option<&crate::journal::types::Report>,
    assessment: Option<&crate::journal::types::Assessment>,
) -> String {
    let full = {
        let mut line = format!(
            "\n- {} · {title:.48} · {phase} · 담당 {owner} · 비교 요청 {judge}",
            task.id
        );
        if let Some(r) = report {
            line.push_str(&format!(" · 마지막 보고 {} ({})", r.id, r.actor));
            if let Some(a) = assessment {
                let verdict = match a.verdict {
                    Verdict::Accept => "수락",
                    Verdict::Reject => "반려",
                };
                line.push_str(&format!(" · {verdict} {}", a.id));
            }
        } else {
            line.push_str(" · 보고 미확인");
        }
        line
    };
    if full.len() <= ROW_LIMIT {
        return full;
    }
    compact_row(&task.id, title, phase)
}

fn look_record(db: &Connection, task: &str, accepted_at: &str) -> Result<(i64, Option<String>)> {
    db.query_row(
        "SELECT count(*), max(r.created_at) FROM workspace_retros r
         JOIN workspace_retro_tasks listed ON listed.retro=r.id AND listed.task=?2
         WHERE r.created_at > max(?1, COALESCE(
             (SELECT min(json_extract(i.document,'$.recorded_at')) FROM workspace_interpretations i
              WHERE json_extract(i.document,'$.kind')='work' AND json_extract(i.document,'$.object')=?2
                AND i.thread IN (SELECT thread FROM workspace_retros)), ?1))",
        rusqlite::params![accepted_at, task],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(Into::into)
}

fn last_listed(db: &Connection, task: &str) -> Result<Option<String>> {
    db.query_row(
        "SELECT max(r.created_at) FROM workspace_retros r
         JOIN workspace_retro_tasks listed ON listed.retro=r.id AND listed.task=?1",
        [task],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

struct Row {
    id: String,
    line: String,
    accepted_at: String,
    looks: i64,
    last_look: Option<String>,
    last_listed: Option<String>,
}

fn take_rows(
    candidates: Vec<Row>,
    cap: usize,
    chosen: &mut Vec<Row>,
    remaining: &mut Vec<Row>,
) -> usize {
    let mut used = 0;
    for row in candidates {
        if used + row.line.len() <= cap {
            used += row.line.len();
            chosen.push(row);
        } else {
            remaining.push(row);
        }
    }
    used
}

fn add_leftover(mut rows: Vec<Row>, chosen: &mut Vec<Row>, total_budget: usize, used: &mut usize) {
    for row in rows.drain(..) {
        if *used + row.line.len() <= total_budget {
            *used += row.line.len();
            chosen.push(row);
        }
    }
}

/// Only called inside the due post's transaction. Use the actual previous post,
/// not a rolling day. Both timestamps are UTC milliseconds. Include ties since
/// an assessment can commit just after the post within the same millisecond.
pub(super) fn summary(
    db: &Connection,
    tasks: &[Task],
    index: &mut serde_json::Value,
) -> Result<(String, Vec<String>)> {
    let mut query = db.prepare(
        "SELECT json_extract(i.document,'$.object'), t.session
         FROM workspace_retros r JOIN workspace_interpretations i ON i.thread=r.thread
         LEFT JOIN workspace_threads t ON t.id=json_extract(i.document,'$.object')
         WHERE json_extract(i.document,'$.kind')='work'",
    )?;
    let routes = query
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<String, Option<String>>>>()?;
    let ids: Vec<&str> = tasks
        .iter()
        .filter(|t| routes.contains_key(&t.id))
        .map(|t| t.id.as_str())
        .collect();
    let effects = effects(db, &ids)?;
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let mut heading = String::from("이전 회고 후속 과제 · 개선 효과 미확인");
    let linked_empty = !tasks.iter().any(|t| routes.contains_key(&t.id));
    if linked_empty {
        heading.push_str("\n- 직접 연결된 과제 미확인");
    }
    let mut fresh = Vec::new();
    let mut awaiting = Vec::new();
    let mut unfinished = Vec::new();
    let mut all_ids = Vec::new();
    for task in tasks.iter().filter(|t| routes.contains_key(&t.id)) {
        let report = task.reports.last();
        let assessment = report.and_then(|r| task.assessment_for(r));
        let judge = mains.judge(task);
        let (effect, record) = effect_of(db, task, &effects, &judge)?;
        let accepted_at = if task.state.phase == Phase::Accepted {
            assessment
                .filter(|a| a.verdict == Verdict::Accept)
                .map(|a| a.recorded_at.clone())
        } else {
            None
        };
        let (looks, last_look) = match accepted_at.as_deref() {
            Some(at) => look_record(db, &task.id, at)?,
            None => (0, None),
        };
        let fresh_acceptance = accepted_at.is_some() && looks == 0;
        if !retro_action(task.state.phase, fresh_acceptance, effect) {
            continue;
        }
        all_ids.push(task.id.clone());
        let owner = routes[&task.id].as_deref().unwrap_or("미지정");
        let title = task.requirements().title.lines().next().unwrap_or_default();
        let line = if task.state.phase == Phase::Accepted {
            accepted_row(
                task, title, owner, &judge, report, assessment, effect, &record,
            )
        } else {
            let phase = match task.state.phase {
                Phase::Ready => "착수 전",
                Phase::Running => "진행 중",
                Phase::Waiting => "대기",
                Phase::Reported => "판정 대기",
                Phase::Cancelled => unreachable!(),
                Phase::Accepted => unreachable!(),
            };
            open_row(task, title, owner, &judge, phase, report, assessment)
        };
        let row = Row {
            id: task.id.clone(),
            line,
            accepted_at: accepted_at.unwrap_or_default(),
            looks,
            last_look,
            last_listed: if task.state.phase == Phase::Accepted {
                None
            } else {
                last_listed(db, &task.id)?
            },
        };
        if task.state.phase == Phase::Accepted {
            if fresh_acceptance {
                fresh.push(row);
            } else {
                awaiting.push(row);
            }
        } else {
            unfinished.push(row);
        }
    }
    fresh.sort_by(|a, b| {
        a.accepted_at
            .cmp(&b.accepted_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    awaiting.sort_by(|a, b| {
        a.last_look
            .cmp(&b.last_look)
            .then_with(|| a.looks.cmp(&b.looks))
            .then_with(|| a.id.cmp(&b.id))
    });
    unfinished.sort_by(|a, b| {
        a.last_listed
            .cmp(&b.last_listed)
            .then_with(|| a.id.cmp(&b.id))
    });
    let total_budget = BODY_BUDGET.saturating_sub(heading.len());
    let awaiting_reserve = if awaiting.is_empty() {
        0
    } else {
        total_budget.min(ACCEPTED_SLICE)
    };
    let unfinished_reserve = if unfinished.is_empty() {
        0
    } else {
        total_budget
            .saturating_sub(awaiting_reserve)
            .min(UNFINISHED_SLICE)
    };
    let fresh_cap = total_budget.saturating_sub(awaiting_reserve + unfinished_reserve);

    let mut chosen_fresh = Vec::new();
    let mut rest_fresh = Vec::new();
    let fresh_used = take_rows(fresh, fresh_cap, &mut chosen_fresh, &mut rest_fresh);

    let accepted_cap = total_budget
        .saturating_sub(fresh_used)
        .saturating_sub(unfinished_reserve);
    let mut chosen_accepted = Vec::new();
    let mut rest_accepted = Vec::new();
    let accepted_used = take_rows(
        awaiting,
        accepted_cap,
        &mut chosen_accepted,
        &mut rest_accepted,
    );

    let unfinished_cap = total_budget
        .saturating_sub(fresh_used)
        .saturating_sub(accepted_used);
    let mut chosen_unfinished = Vec::new();
    let mut rest_unfinished = Vec::new();
    let unfinished_used = take_rows(
        unfinished,
        unfinished_cap,
        &mut chosen_unfinished,
        &mut rest_unfinished,
    );

    let mut used = fresh_used + accepted_used + unfinished_used;
    add_leftover(rest_fresh, &mut chosen_fresh, total_budget, &mut used);
    add_leftover(rest_accepted, &mut chosen_accepted, total_budget, &mut used);
    add_leftover(
        rest_unfinished,
        &mut chosen_unfinished,
        total_budget,
        &mut used,
    );

    let mut body = heading;
    let mut listed = Vec::new();
    let chosen_ids: std::collections::HashSet<String> = chosen_fresh
        .iter()
        .chain(chosen_accepted.iter())
        .chain(chosen_unfinished.iter())
        .map(|row| row.id.clone())
        .collect();
    for row in chosen_fresh
        .into_iter()
        .chain(chosen_accepted)
        .chain(chosen_unfinished)
    {
        body.push_str(&row.line);
        listed.push(row.id);
    }
    let omitted: Vec<String> = all_ids
        .into_iter()
        .filter(|id| !chosen_ids.contains(id))
        .collect();
    if !omitted.is_empty() {
        index["tasks"] = serde_json::json!(omitted);
        body.push_str(&format!(
            "\n- 외 {}건 · 아래 생략 목록의 tasks 참조",
            omitted.len()
        ));
    }
    if !body.contains('\n') {
        body.push_str("\n- 진행 중이거나 새로 수락된 과제 없음");
    }
    body.push_str(
        "\n다음 같은 사건의 전후 근거와 새 실험 또는 보류 이유를 이 회고에 답글로 남기세요. 수락된 과제의 효과는 'ac:effect:improved|recurred|not-yet|stopped 과제ID 근거' 댓글로 남겨야 목록에서 빠집니다(improved·stopped만).",
    );
    Ok((body, listed))
}

#[cfg(test)]
mod tests;
