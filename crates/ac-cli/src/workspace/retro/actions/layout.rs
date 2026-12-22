use super::{Record, claimed_label, effect_label, shown};
use crate::journal::Verdict;
use crate::journal::types::Task;
use crate::workspace::board::generated::Effect;

pub(super) const ROW_LIMIT: usize = 384;
pub(super) const ACCEPTED_SLICE: usize = 768;
pub(super) const UNFINISHED_SLICE: usize = 384;
pub(super) const BODY_BUDGET: usize = 2048;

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

pub(super) fn compact_accepted(effect: Effect, record: &Option<Record>, budget: usize) -> String {
    let label = record.as_ref().map_or_else(
        || effect_label(effect).to_owned(),
        |r| claimed_label(effect, r),
    );
    if budget <= label.len() {
        return prefix_bytes(&label, budget);
    }
    let Some(r) = record else {
        return label;
    };
    let prefix = format!("{label} · 근거 ");
    let fixed = prefix.len() + " (".len() + ")".len();
    if budget <= fixed {
        return label;
    }
    let rest = budget - fixed;
    let actor_budget = rest.min(48);
    let evidence_budget = rest - actor_budget;
    let actor = cut_bytes(&r.actor, actor_budget);
    let evidence = cut_bytes(&r.evidence, evidence_budget);
    format!("{prefix}{evidence} ({actor})")
}

pub(super) fn compact_row(task: &str, title: &str, phase: &str) -> String {
    let prefix = format!("\n- {task} · ");
    let suffix = format!(" · {phase}");
    let room = ROW_LIMIT.saturating_sub(prefix.len() + suffix.len());
    format!("{prefix}{}{suffix}", cut_bytes(title, room))
}

pub(super) fn accepted_row(
    task: &Task,
    title: &str,
    owner: &str,
    judge: &str,
    report: Option<&crate::journal::types::Report>,
    assessment: Option<&crate::journal::types::Assessment>,
    (effect, record): (Effect, &Option<Record>),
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
    compact_accepted_row(&task.id, title, effect, record)
}

pub(super) fn compact_accepted_row(
    task: &str,
    title: &str,
    effect: Effect,
    record: &Option<Record>,
) -> String {
    let head = format!(
        "\n- {task} · {} · 과제 수락 · ",
        cut_bytes(title, ROW_LIMIT / 4)
    );
    let room = ROW_LIMIT.saturating_sub(head.len());
    format!("{head}{}", compact_accepted(effect, record, room))
}

pub(super) fn open_row(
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

pub(super) struct Row {
    pub(super) id: String,
    pub(super) line: String,
    pub(super) accepted_at: String,
    pub(super) looks: i64,
    pub(super) last_look: Option<String>,
    pub(super) last_listed: Option<String>,
}

pub(super) fn take_rows(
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

pub(super) fn add_leftover(
    mut rows: Vec<Row>,
    chosen: &mut Vec<Row>,
    total_budget: usize,
    used: &mut usize,
) {
    for row in rows.drain(..) {
        if *used + row.line.len() <= total_budget {
            *used += row.line.len();
            chosen.push(row);
        }
    }
}
