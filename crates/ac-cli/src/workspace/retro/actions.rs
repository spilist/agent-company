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
        Effect::Improved | Effect::Stopped => "효과 확인",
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

/// Only called inside the due post's transaction. Use the actual previous post,
/// not a rolling day. Both timestamps are UTC milliseconds. Include ties since
/// an assessment can commit just after the post within the same millisecond.
pub(super) fn summary(db: &Connection, tasks: &[Task]) -> Result<(String, Vec<String>)> {
    let mut query = db.prepare(
        "SELECT json_extract(i.document,'$.object'), t.session
         FROM workspace_retros r JOIN workspace_interpretations i ON i.thread=r.thread
         LEFT JOIN workspace_threads t ON t.id=json_extract(i.document,'$.object')
         WHERE json_extract(i.document,'$.kind')='work'",
    )?;
    let routes = query
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<String, Option<String>>>>()?;
    let previous: Option<String> =
        db.query_row("SELECT max(created_at) FROM workspace_retros", [], |r| {
            r.get(0)
        })?;
    let ids: Vec<&str> = tasks
        .iter()
        .filter(|t| routes.contains_key(&t.id))
        .map(|t| t.id.as_str())
        .collect();
    let effects = effects(db, &ids)?;
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let mut body = String::from("이전 회고 후속 과제 · 개선 효과 미확인");
    let mut linked: Vec<_> = tasks
        .iter()
        .filter(|t| routes.contains_key(&t.id))
        .collect();
    let fresh_of = |t: &Task| {
        t.reports
            .last()
            .and_then(|r| t.assessment_for(r))
            .is_some_and(|a| {
                a.verdict == Verdict::Accept && Some(&a.recorded_at) >= previous.as_ref()
            })
    };
    linked.sort_by_key(|t| match (t.state.phase == Phase::Accepted, fresh_of(t)) {
        (true, true) => 0,
        (false, _) => 1,
        (true, false) => 2,
    });
    if linked.is_empty() {
        body.push_str("\n- 직접 연결된 과제 미확인");
    }
    let mut omitted = 0;
    let mut listed = Vec::new();
    for task in linked {
        let report = task.reports.last();
        let assessment = report.and_then(|r| task.assessment_for(r));
        let fresh = fresh_of(task);
        let judge = mains.judge(task);
        let (effect, record) = effect_of(db, task, &effects, &judge)?;
        if !retro_action(task.state.phase, fresh, effect) {
            continue;
        }
        let phase = match task.state.phase {
            Phase::Ready => "착수 전",
            Phase::Running => "진행 중",
            Phase::Waiting => "대기",
            Phase::Reported => "판정 대기",
            Phase::Accepted => "과제 수락",
            Phase::Cancelled => unreachable!(),
        };
        let phase = match (task.state.phase, effect) {
            (Phase::Accepted, _) => format!("{phase} · {}", shown(effect, &record)),
            _ => phase.to_owned(),
        };
        let owner = routes[&task.id].as_deref().unwrap_or("미지정");
        let title = task.requirements().title.lines().next().unwrap_or_default();
        let mut line = format!(
            "\n- {} · {title:.48} · {phase} · 담당 {owner} · 비교 요청 {}",
            task.id,
            mains.judge(task)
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
        if body.len() + line.len() <= 2048 {
            body.push_str(&line);
            listed.push(task.id.clone());
        } else {
            omitted += 1;
        }
    }
    if omitted > 0 {
        body.push_str(&format!("\n- 외 {omitted}건 · 전체는 workspace show → 각 회고 threads[].derived[].task → journal.tasks[]의 reports와 assessments"));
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
