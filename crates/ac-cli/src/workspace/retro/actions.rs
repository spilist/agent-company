use super::{Connection, Result, Task};
use crate::journal::{Verdict, generated::Phase};
use crate::workspace::board::generated::{Effect, effect_seen, fewer, retro_action};
use crate::workspace::lifecycle::Mains;
use std::collections::HashMap;

mod layout;
use layout::{
    ACCEPTED_SLICE, BODY_BUDGET, Row, UNFINISHED_SLICE, accepted_row, add_leftover, open_row,
    take_rows,
};

const RETROS_LISTING_TASK: &str =
    "workspace_retros r JOIN workspace_comments body ON body.id=r.id||'-body'
     AND instr(body.body, char(10)||'- '||?1||' · ') BETWEEN 1
         AND instr(body.body||char(10)||'열린 목표 ', char(10)||'열린 목표 ')
     WHERE true";

const AFTER_ACCEPTANCE_AND_LINK: &str = "r.created_at > max(?2, COALESCE(
     (SELECT min(json_extract(i.document,'$.recorded_at')) FROM workspace_interpretations i
      WHERE json_extract(i.document,'$.kind')='work' AND json_extract(i.document,'$.object')=?1
        AND i.thread IN (SELECT thread FROM workspace_retros)), ?2))";

#[derive(Clone)]
pub(in crate::workspace) struct Record {
    pub effect: Effect,
    pub evidence: String,
    at: String,
    sequence: Option<i64>,
    pub actor: String,
    main: bool,
}

fn counted(evidence: &str) -> bool {
    let side = |text: &str| {
        let (seen, chances) = text.split_once('/')?;
        let number = |n: &str| n.parse::<u16>().ok().map(u64::from);
        Some((number(seen)?, number(chances)?))
    };
    let first = evidence.split(' ').next().unwrap_or_default();
    first
        .split_once("->")
        .or_else(|| first.split_once('→'))
        .and_then(|(before, after)| Some((side(before)?, side(after)?)))
        .is_some_and(|((before, chances), (after, later))| {
            fewer(chances, later, (after + 3) * chances, before * later)
        })
}

impl Record {
    fn later_than(&self, other: &Record) -> Option<bool> {
        if self.at != other.at {
            return Some(self.at > other.at);
        }
        Some(self.sequence? > other.sequence?)
    }
}

fn effects(db: &Connection) -> Result<HashMap<String, Vec<Record>>> {
    let mut query = db.prepare(
        "SELECT COALESCE(a.body,c.body), COALESCE(a.recorded_at,c.recorded_at),
                CASE WHEN a.sequence IS NULL THEN c.sequence END, c.actor, c.thread,
                c.thread IN (SELECT thread FROM workspace_retros),
                COALESCE(json_extract(c.source,'$.record.main'),0)
         FROM workspace_comments c
         LEFT JOIN workspace_amendments a ON a.comment=c.id AND a.sequence=
              (SELECT max(sequence) FROM workspace_amendments WHERE comment=c.id)
         WHERE c.id IN (SELECT id FROM workspace_comments WHERE body GLOB 'ac:effect:*'
                        UNION SELECT comment FROM workspace_amendments WHERE body GLOB 'ac:effect:*')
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
            main: row.get(6)?,
        });
    }
    Ok(found)
}

fn seated(claim: &Record, task: &Task, mains: &Mains) -> bool {
    let named = &task.requirements().consumer;
    let reporter = task.reports.last().is_some_and(|r| r.actor == claim.actor);
    claim.actor == "commander"
        || crate::workspace::generated::seated(
            claim.actor == *named,
            mains.held(named),
            claim.main && !reporter,
        )
}

fn before_tracking(db: &Connection, assessment: &str) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM journal WHERE key=?1 AND sequence<=
             (SELECT value FROM workspace_settings WHERE key='retro_effect_sequence'))",
        [assessment],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

fn latest(all: &[Record], seated: impl Fn(&Record) -> bool) -> Option<&Record> {
    let own: Vec<&Record> = all.iter().filter(|r| seated(r)).collect();
    let mut top = own
        .iter()
        .filter(|r| !own.iter().any(|o| o.later_than(r) == Some(true)));
    let first = *top.next()?;
    top.all(|r| r.effect == first.effect).then_some(first)
}

fn effect_of(
    db: &Connection,
    task: &Task,
    effects: &HashMap<String, Vec<Record>>,
    mains: &Mains,
) -> Result<Option<(Effect, Option<Record>)>> {
    let assessment = task.reports.last().and_then(|r| task.assessment_for(r));
    let accepted = task.state.phase == Phase::Accepted;
    let Some(a) = assessment.filter(|a| accepted && a.verdict == Verdict::Accept) else {
        return Ok(Some((Effect::Unobserved, None)));
    };
    let claim = effects
        .get(&task.id)
        .and_then(|all| latest(all, |r| seated(r, task, mains)))
        .filter(|r| r.at > a.recorded_at);
    let Some(r) = claim else {
        return Ok((!before_tracking(db, &a.id)?).then_some((Effect::Unobserved, None)));
    };
    let compared: i64 = db.query_row(
        &format!(
            "SELECT count(*) FROM {RETROS_LISTING_TASK} AND {AFTER_ACCEPTANCE_AND_LINK}
               AND (r.created_at < ?3 OR (r.created_at = ?3 AND body.sequence < ?4))"
        ),
        rusqlite::params![task.id, a.recorded_at, r.at, r.sequence],
        |row| row.get(0),
    )?;
    let effect = effect_seen(r.effect, compared > 1, counted(&r.evidence));
    Ok(Some((effect, Some(r.clone()))))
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
    mains: &Mains,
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
    let effects = effects(db)?;
    for task in journal.tasks.iter().filter(accepted) {
        if !linked.contains(&task.id) {
            continue;
        }
        let Some((effect, record)) = effect_of(db, task, &effects, mains)? else {
            continue;
        };
        for work in goals.iter_mut().flat_map(|g| g.work.iter_mut()) {
            if work.task == task.id {
                work.standing = format!("{} · {}", work.standing, shown(effect, &record));
            }
        }
    }
    Ok(())
}

fn look_record(db: &Connection, task: &str, accepted_at: &str) -> Result<(i64, Option<String>)> {
    db.query_row(
        &format!("SELECT count(*), max(r.created_at) FROM {RETROS_LISTING_TASK} AND {AFTER_ACCEPTANCE_AND_LINK}"),
        [task, accepted_at],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .map_err(Into::into)
}

fn last_listed(db: &Connection, task: &str) -> Result<Option<String>> {
    db.query_row(
        &format!("SELECT max(r.created_at) FROM {RETROS_LISTING_TASK}"),
        [task],
        |row| row.get(0),
    )
    .map_err(Into::into)
}

pub(super) fn summary(
    db: &Connection,
    tasks: &[Task],
    index: &mut serde_json::Value,
) -> Result<String> {
    let mut query = db.prepare(
        "SELECT json_extract(i.document,'$.object'), t.session
         FROM workspace_retros r JOIN workspace_interpretations i ON i.thread=r.thread
         LEFT JOIN workspace_threads t ON t.id=json_extract(i.document,'$.object')
         WHERE json_extract(i.document,'$.kind')='work'",
    )?;
    let routes = query
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<String, Option<String>>>>()?;
    let effects = effects(db)?;
    let mains = Mains::read(db)?;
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
        let Some((effect, record)) = effect_of(db, task, &effects, &mains)? else {
            continue;
        };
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
                task,
                title,
                owner,
                &judge,
                report,
                assessment,
                (effect, &record),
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
        "\n다음 같은 사건의 전후 근거와 새 실험 또는 보류 이유를 이 회고에 답글로 남기세요. 수락된 과제의 효과는 'ac:effect:improved|recurred|not-yet|stopped 과제ID 근거' 댓글로 남겨야 목록에서 빠집니다(improved·stopped만). improved의 근거는 '전 횟수/기회->후 횟수/기회'로 시작합니다. 예: 9/12->1/10. 전후 기회가 각각 3번 이상이고 이전 비율로 예상한 것보다 3번 이상 줄어야 효과 확인이며, 아니면 효과 미확인으로 남습니다.",
    );
    Ok(body)
}

#[cfg(test)]
mod tests;
