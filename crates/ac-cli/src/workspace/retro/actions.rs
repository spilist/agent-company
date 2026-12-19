use super::{Connection, Result, Task};
use crate::journal::{Verdict, generated::Phase};
use crate::workspace::board::generated::{Effect, effect_seen, retro_action};
use std::collections::HashMap;

/// One `ac:effect:<kind> <task> <evidence>` comment (improved, recurred, not-yet, stopped), read
/// as last amended: the effect, its time and its author.
struct Record {
    effect: Effect,
    at: String,
    actor: String,
}

/// Every record by task, in the order made, from the task's own conversation or a retro one. A
/// record on another task's conversation names nothing there and is not kept.
fn effects(db: &Connection) -> Result<HashMap<String, Vec<Record>>> {
    let mut query = db.prepare(
        "SELECT COALESCE((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.body),
                c.recorded_at, c.actor, c.thread, c.thread IN (SELECT thread FROM workspace_retros)
         FROM workspace_comments c JOIN workspace_threads t ON t.id=c.thread
         WHERE (t.target_key GLOB 'task:*' OR c.thread IN (SELECT thread FROM workspace_retros))
         ORDER BY c.sequence",
    )?;
    let mut rows = query.query([])?;
    let mut found: HashMap<String, Vec<Record>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let body: String = row.get(0)?;
        let Some(rest) = body.strip_prefix("ac:effect:") else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let (Some(kind), Some(task), Some(_evidence)) = (words.next(), words.next(), words.next())
        else {
            continue;
        };
        let effect = match kind {
            "improved" => Effect::Improved,
            "recurred" => Effect::Recurred,
            "not-yet" => Effect::NotYet,
            "stopped" => Effect::Stopped,
            _ => continue,
        };
        let on_retro: bool = row.get(4)?;
        let thread: String = row.get(3)?;
        if !on_retro && thread != task {
            continue;
        }
        found.entry(task.to_owned()).or_default().push(Record {
            effect,
            at: row.get(1)?,
            actor: row.get(2)?,
        });
    }
    Ok(found)
}

/// Only called inside the due post's transaction. Use the actual previous post,
/// not a rolling day. Both timestamps are UTC milliseconds. Include ties since
/// an assessment can commit just after the post within the same millisecond.
pub(super) fn summary(db: &Connection, tasks: &[Task]) -> Result<String> {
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
    let effects = effects(db)?;
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let mut body = String::from("이전 회고 후속 과제 · 개선 효과 미확인");
    let mut linked: Vec<_> = tasks
        .iter()
        .filter(|t| routes.contains_key(&t.id))
        .collect();
    // Fresh decisions have only one opportunity to appear, then unfinished work, then accepted
    // work still awaiting its effect, so stale rows never crowd out the rest. IDs stay ordered
    // within each group.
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
    for task in linked {
        let report = task.reports.last();
        let assessment = report.and_then(|r| task.assessment_for(r));
        let fresh = fresh_of(task);
        // Only the commander or the one asked to compare can speak, and only a record made after
        // the acceptance speaks for it; the latest such record counts. The first retro after the
        // acceptance is only the first look, so an improvement needs a later one.
        let judge = mains.judge(task);
        let record = effects.get(&task.id).and_then(|all| {
            all.iter()
                .rev()
                .find(|r| r.actor == "commander" || r.actor == judge)
        });
        let effect = match (assessment, record) {
            (Some(a), Some(Record { effect, at, .. }))
                if a.verdict == Verdict::Accept && *at >= a.recorded_at =>
            {
                let compared: i64 = db.query_row(
                    "SELECT count(*) FROM workspace_retros WHERE created_at >= ?1 AND created_at <= ?2",
                    [&a.recorded_at, at],
                    |r| r.get(0),
                )?;
                effect_seen(*effect, compared > 1)
            }
            _ => Effect::Unobserved,
        };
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
            (Phase::Accepted, Effect::Recurred) => "과제 수락 · 재발".to_owned(),
            (Phase::Accepted, Effect::NotYet) => "과제 수락 · 비교 기회 없음".to_owned(),
            (Phase::Accepted, Effect::Improved | Effect::Stopped) => format!("{phase} · 효과 확인"),
            (Phase::Accepted, Effect::Unobserved) => format!("{phase} · 효과 미확인"),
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
    Ok(body)
}
