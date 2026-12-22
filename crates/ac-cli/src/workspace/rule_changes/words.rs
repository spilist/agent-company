use super::super::rule_decision::width;
use super::table::RESULT_WIDTH;
use serde_json::Value;

const UNCOMPARED_WIDTH: usize = 210;
pub(super) const CASE_WIDTH: usize = 460;
pub(super) const JUDGE_RULE: &str = "workspace::judges";
pub(super) const ACTION_RULE: &str = "journal::action_rule";

pub(super) fn case_label(rule: &str, args: &[Value]) -> String {
    if rule == JUDGE_RULE && args.len() == 4 && args.iter().all(|value| value.is_boolean()) {
        return [
            if args[0].as_bool() == Some(true) {
                "소비자 본인"
            } else {
                "소비자 아님"
            },
            if args[1].as_bool() == Some(true) {
                "소비자의 메인 이력 있음"
            } else {
                "소비자의 메인 이력 없음"
            },
            if args[2].as_bool() == Some(true) {
                "평가자가 현재 메인"
            } else {
                "평가자가 현재 메인 아님"
            },
            if args[3].as_bool() == Some(true) {
                "평가자가 보고자"
            } else {
                "평가자가 보고자 아님"
            },
        ]
        .join(" · ");
    }
    args.iter()
        .enumerate()
        .map(|(at, arg)| plain(arg, word(rule, at == action_argument(rule))))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn result_label(rule: &str, result: &Value) -> String {
    if rule == JUDGE_RULE
        && let Some(value) = result.as_bool()
    {
        return if value {
            "평가 가능"
        } else {
            "평가 불가"
        }
        .into();
    }
    if let (ACTION_RULE, Some(fields)) = (rule, result.as_array()) {
        return action_rule(fields, |at| at > 0 && fields[at] != false);
    }
    plain(result, word(rule, false))
}

pub(super) type Word = fn(&str) -> &str;

pub(super) fn plain(value: &Value, word: Word) -> String {
    match value {
        Value::Bool(true) => "예".into(),
        Value::Bool(false) => "아니요".into(),
        Value::Null => "없음".into(),
        Value::Array(items) => match items.as_slice() {
            [] => "빈 목록".into(),
            [Value::String(name)] => word(name).into(),
            items => items
                .iter()
                .map(|item| match item.as_array() {
                    Some(inner) if inner.len() > 1 => format!("({})", plain(item, word)),
                    _ => plain(item, word),
                })
                .collect::<Vec<_>>()
                .join(", "),
        },
        _ => value.to_string(),
    }
}

pub(super) fn action_rule(fields: &[Value], shown: impl Fn(usize) -> bool) -> String {
    const NAMES: [&str; 7] = [
        "동작",
        "시작 단계",
        "다음 단계",
        "조건",
        "요구 버전 올림",
        "담당 차례 올림",
        "담당자 비움",
    ];
    fields
        .iter()
        .enumerate()
        .filter(|(at, _)| shown(*at))
        .map(|(at, field)| {
            let name = NAMES.get(at).copied().unwrap_or("이름 없는 항목");
            format!("{name}: {}", plain(field, word(ACTION_RULE, at == 0)))
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

pub(super) fn action_argument(rule: &str) -> usize {
    match rule {
        "journal::advance" | "journal::refusal" | "journal::refusal_message" => 1,
        "journal::guard_meaning" => usize::MAX,
        _ => 0,
    }
}

pub(super) fn word(rule: &str, action: bool) -> Word {
    match (rule.starts_with("journal::"), action) {
        (false, _) => |name| name,
        (true, true) => |name| match name {
            "Claim" => "맡기",
            "Report" => "보고",
            "Wait" => "기다리기",
            "Accept" => "수락",
            "Reject" => "돌려보내기",
            "Cancel" => "취소",
            "Revise" => "요구 고치기",
            "Resume" => "이어서 하기",
            _ => name,
        },
        (true, false) => |name| match name {
            "Mission" => "목표 그대로",
            "Owner" => "담당자 본인",
            "Consumer" => "판정할 사람 본인",
            "Report" => "최신 보고 판정",
            "Evidence" => "근거 있음",
            "Counterexample" => "틀린 경우 확인",
            "Released" => "선행 과업 모두 수락됨",
            "Unheld" => "기다리는 선행 과업 없음",
            "Ready" => "시작 전",
            "Running" => "진행 중",
            "Waiting" => "기다리는 중",
            "Reported" => "보고됨",
            "Accepted" => "수락됨",
            "Cancelled" => "취소됨",
            _ => name,
        },
    }
}

pub(super) fn result_width(rule: &str) -> usize {
    if rule == ACTION_RULE {
        usize::MAX
    } else {
        RESULT_WIDTH
    }
}

pub(super) fn labels(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| rule_label(name)).collect()
}

pub(super) fn rule_label(rule: &str) -> String {
    match rule {
        JUDGE_RULE => "평가자 자리",
        ACTION_RULE => "과업 동작의 조건",
        "journal::action_word" => "과업 동작의 이름",
        "journal::advance" => "과업의 다음 상태",
        "journal::first_missing" => "처음 빠진 조건",
        "journal::guard_meaning" => "조건 설명",
        "journal::refusal" => "과업 동작 거절",
        "journal::refusal_message" => "거절 문구",
        _ => return format!("{rule}(코드 이름)"),
    }
    .into()
}

pub(super) fn action_cells(was: &Value, now: &Value) -> Option<(String, String)> {
    let (old, new) = (was.as_array()?, now.as_array()?);
    if old.len() != 7 || new.len() != 7 {
        return None;
    }
    let (mut before, mut after) = (Vec::new(), Vec::new());
    for at in (0..7).filter(|at| old[*at] != new[*at]) {
        let (Some(was), Some(now), 3) = (old[at].as_array(), new[at].as_array(), at) else {
            before.push(action_rule(old, |field| field == at));
            after.push(action_rule(new, |field| field == at));
            continue;
        };
        let only = |from: &[Value], other: &[Value]| {
            let found = from.iter().filter(|item| !other.contains(item));
            let text = |item| plain(item, word(ACTION_RULE, false));
            found.map(text).collect::<Vec<_>>().join(", ")
        };
        let (removed, added) = (only(was, now), only(now, was));
        if removed.is_empty() && added.is_empty() && was.len() == now.len() {
            before.push("조건 순서".to_owned());
            after.push("조건 순서만 바뀜".to_owned());
            continue;
        }
        let cell = |label: &str, items: &str, all: usize| match items {
            "" => format!("조건 {all}개"),
            _ => format!("{label}: {items}"),
        };
        before.push(cell("조건 삭제", &removed, was.len()));
        after.push(cell("조건 추가", &added, now.len()));
    }
    Some((before.join(" / "), after.join(" / ")))
}

pub(super) fn changed_items(was: &str, now: &str) -> String {
    let old: Vec<&str> = was.split(", ").collect();
    let items: Vec<&str> = now.split(", ").collect();
    let kept = items.iter().any(|item| old.contains(item));
    let marked = items.iter().map(|item| {
        if kept && !old.contains(item) {
            format!("**{}**", escaped(item))
        } else {
            escaped(item)
        }
    });
    marked.collect::<Vec<_>>().join(", ")
}

pub(super) fn escaped(text: &str) -> String {
    let mut cell = String::new();
    for char in text.chars() {
        if "\\|`*_[]~<&".contains(char) {
            cell.push('\\');
        }
        cell.push(if char.is_control() { ' ' } else { char });
    }
    cell
}

pub(super) fn excerpt(text: &str, start: usize, limit: usize) -> String {
    let mut shown = String::from(if start > 0 { "…" } else { "" });
    let mut used = width(&shown);
    for char in text.chars().skip(start) {
        used += width(char.encode_utf8(&mut [0; 4]));
        if used > limit {
            shown.push('…');
            break;
        }
        shown.push(char);
    }
    shown
}

pub(super) fn action_course(fields: &Value) -> String {
    let text = |at: usize| plain(&fields[at], word(ACTION_RULE, false));
    format!("{} → {}, {}", text(1), text(2), text(3))
}

pub(super) fn all_of(items: &[String]) -> String {
    escaped(&items.join(", "))
}

pub(super) fn some_of(items: &[String]) -> String {
    let fitting = (2..=items.len())
        .take_while(|end| width(&items[..*end].join(", ")) <= UNCOMPARED_WIDTH)
        .last()
        .unwrap_or(1.min(items.len()));
    let mut text = escaped(&items[..fitting].join(", "));
    if fitting < items.len() {
        text = format!("{text} 외 {}개", items.len() - fitting);
    }
    text
}

pub(super) fn marked(name: &str, rows: &[(String, String, String)]) -> Vec<String> {
    let parts: Vec<Vec<String>> = rows
        .iter()
        .map(|(case, _, _)| {
            let case = excerpt(case, 0, CASE_WIDTH);
            let split = if case.contains(" · ") { " · " } else { ", " };
            case.split(split).map(escaped).collect()
        })
        .collect();
    let differs = |at: usize| parts.iter().any(|other| other.get(at) != parts[0].get(at));
    let longest = parts.iter().map(Vec::len).max().unwrap_or(0);
    let telling = (0..longest).filter(|at| differs(*at)).count() == 1;
    rows.iter()
        .zip(&parts)
        .map(|((case, was, now), own)| {
            let split = if case.contains(" · ") { " · " } else { ", " };
            let marked = own.iter().enumerate().map(|(at, part)| {
                if telling && differs(at) {
                    format!("**{part}**")
                } else {
                    part.clone()
                }
            });
            row(name, &marked.collect::<Vec<_>>().join(split), was, now)
        })
        .collect()
}

pub(super) fn differing(name: &str, was: &Value, now: &Value) -> (String, String) {
    let mut labels = match (was.as_array(), now.as_array()) {
        (Some(old), Some(new)) if name == ACTION_RULE && old.len() == new.len() => {
            let changed = |at: usize| old[at] != new[at];
            (action_rule(old, changed), action_rule(new, changed))
        }
        _ => (result_label(name, was), result_label(name, now)),
    };
    if labels.0 == labels.1 {
        labels = (was.to_string(), now.to_string());
    }
    let limit = result_width(name);
    let common = labels
        .0
        .chars()
        .zip(labels.1.chars())
        .take_while(|(old, new)| old == new)
        .count();
    let start = if [&labels.0, &labels.1]
        .iter()
        .all(|label| width(label) <= limit)
    {
        0
    } else {
        common.saturating_sub(8)
    };
    (
        excerpt(&labels.0, start, limit),
        excerpt(&labels.1, start, limit),
    )
}

pub(super) fn row(name: &str, case: &str, was: &str, now: &str) -> String {
    let label = escaped(&rule_label(name));
    let (was, now) = (escaped(was), changed_items(was, now));
    format!("| {label} | {case} | {was} | {now} |\n")
}
