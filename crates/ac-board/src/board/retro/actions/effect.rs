use super::counts;
use crate::board::generated::{Effect, effect_seen};
use crate::board::{Result, lifecycle::Mains};
use crate::journal::{Verdict, generated::Phase, types::Task};
use rusqlite::Connection;
use std::collections::HashMap;

pub(super) const RETROS_LISTING_TASK: &str =
    "workspace_retros r JOIN workspace_comments body ON body.id=r.id||'-body'
     AND instr(body.body, char(10)||'- '||?1||' · ') BETWEEN 1
         AND instr(body.body||char(10)||'열린 목표 ', char(10)||'열린 목표 ')
     WHERE true";

pub(super) const AFTER_ACCEPTANCE_AND_LINK: &str = "r.created_at > max(?2, COALESCE(
     (SELECT min(json_extract(i.document,'$.recorded_at')) FROM workspace_interpretations i
      WHERE json_extract(i.document,'$.kind')='work' AND json_extract(i.document,'$.object')=?1
        AND i.thread IN (SELECT thread FROM workspace_retros)), ?2))";

#[derive(Clone)]
pub(crate) struct Record {
    pub effect: Effect,
    pub evidence: String,
    pub(super) at: String,
    pub(super) sequence: Option<i64>,
    pub actor: String,
    pub(super) main: bool,
    pub(super) stand_in: bool,
}

impl Record {
    fn later_than(&self, other: &Record) -> Option<bool> {
        if self.at != other.at {
            return Some(self.at > other.at);
        }
        Some(self.sequence? > other.sequence?)
    }
}

pub(super) fn effects(db: &Connection) -> Result<HashMap<String, Vec<Record>>> {
    let mut query = db.prepare(
        "SELECT COALESCE(a.body,c.body), COALESCE(a.recorded_at,c.recorded_at),
                CASE WHEN a.sequence IS NULL THEN c.sequence END, c.actor, c.thread,
                c.thread IN (SELECT thread FROM workspace_retros),
                COALESCE(json_extract(CASE WHEN json_type(a.source,'$.record.stand_in') IS NULL
                          THEN c.source ELSE a.source END,'$.record.main'),0),
                COALESCE(json_extract(COALESCE(a.source,c.source),'$.record.stand_in'),0)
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
            stand_in: row.get(7)?,
        });
    }
    Ok(found)
}

fn seated(claim: &Record, task: &Task, mains: &Mains) -> bool {
    let named = &task.requirements().consumer;
    let reporter = task.reports.last().is_some_and(|r| r.actor == claim.actor);
    claim.actor == "commander"
        || crate::board::threads::generated::seated(
            claim.actor == *named,
            mains.held(named),
            claim.main && !reporter,
            claim.stand_in && !reporter,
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

pub(super) fn latest(all: &[Record], seated: impl Fn(&Record) -> bool) -> Option<&Record> {
    let own: Vec<&Record> = all.iter().filter(|r| seated(r)).collect();
    let mut top = own
        .iter()
        .filter(|r| !own.iter().any(|o| o.later_than(r) == Some(true)));
    let first = *top.next()?;
    top.all(|r| r.effect == first.effect).then_some(first)
}

pub(super) fn effect_of(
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
    let counted = counts::reading(&r.evidence).is_ok();
    let effect = effect_seen(r.effect, compared > 1, counted);
    Ok(Some((effect, Some(r.clone()))))
}

pub(crate) fn effect_label(effect: Effect) -> &'static str {
    match effect {
        Effect::Recurred => "재발",
        Effect::NotYet => "비교 기회 없음",
        Effect::Improved => "효과 확인",
        Effect::Stopped => "추적 중단",
        Effect::Unobserved => "효과 미확인",
    }
}

pub(super) fn claimed_label(effect: Effect, claim: &Record) -> String {
    match (effect, counts::reading(&claim.evidence)) {
        (Effect::Unobserved, Err(reason)) => format!("{}({reason})", effect_label(effect)),
        _ => effect_label(effect).to_owned(),
    }
}

pub(super) fn shown(effect: Effect, record: &Option<Record>) -> String {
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
                claimed_label(effect, r),
                r.actor
            )
        }
        None => effect_label(effect).to_owned(),
    }
}
