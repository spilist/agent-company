use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use super::super::rule_decision::{TABLE_HEADER, fits_phone, width};
use super::{Result, Samples};

type Rows = BTreeMap<String, Vec<Value>>;

const RESULT_WIDTH: usize = 270;
const CASE_WIDTH: usize = 460;
const DETAIL_ROWS: usize = 12;
const LISTED_WIDTH: usize = 480;
const ACTION_RULE: &str = "journal::action_rule";
const LISTS_ITSELF: [&str; 3] = [
    ACTION_RULE,
    "journal::action_word",
    "journal::guard_meaning",
];

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    ResultsChanged,
    InputsDiffer,
    NoSharedInput,
}

struct Change {
    name: String,
    kind: Kind,
    detail: Vec<String>,
    summary: Option<String>,
}

struct Section<'a> {
    changes: Vec<Change>,
    unsampled: [Vec<&'a str>; 2],
    generated: Vec<String>,
    compared: usize,
}

pub(super) fn changed(before: &Samples, after: &Samples, generated: &[&str]) -> Result<String> {
    let mut section = Section {
        changes: Vec::new(),
        unsampled: Default::default(),
        generated: generated
            .iter()
            .map(|path| {
                let start = path.rmatch_indices('/').nth(1).map_or(0, |(at, _)| at + 1);
                path[start..].to_owned()
            })
            .collect(),
        compared: 0,
    };
    for name in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        match (before.get(name), after.get(name)) {
            (Some(old), Some(new)) if old.get() == new.get() => section.compared += 1,
            (Some(old), Some(new)) => {
                let found = change(name, &rows(old.get())?, &rows(new.get())?);
                section.compared += usize::from(
                    found
                        .as_ref()
                        .is_none_or(|change| change.kind != Kind::NoSharedInput),
                );
                section.changes.extend(found);
            }
            (old, _) => section.unsampled[usize::from(old.is_some())].push(name),
        }
    }
    section.changes.sort_by_key(|change| change.kind);
    let named = section.fit(true);
    let counted = section.fit(false);
    [named, counted]
        .into_iter()
        .filter(|(_, text)| fits_phone(text))
        .reduce(|best, next| if next.0 > best.0 { next } else { best })
        .map(|(_, text)| text)
        .ok_or_else(|| "The changed-row table does not fit one phone screen".into())
}

impl Section<'_> {
    fn is_empty(&self) -> bool {
        self.changes.is_empty()
            && self.unsampled.iter().all(Vec::is_empty)
            && self.generated.is_empty()
    }

    fn fit(&self, names: bool) -> (usize, String) {
        let mut shown: Vec<&[String]> = vec![&[]; self.changes.len()];
        let opened: [fn(&Change) -> &[String]; 2] =
            [|change| change.summary.as_slice(), |change| &change.detail];
        for rows in opened {
            for (at, change) in self.changes.iter().enumerate() {
                if rows(change).is_empty() {
                    continue;
                }
                let kept = std::mem::replace(&mut shown[at], rows(change));
                if !fits_phone(&self.written(&shown, names)) {
                    shown[at] = kept;
                }
            }
        }
        let results = self
            .changes
            .iter()
            .zip(&shown)
            .filter(|(change, rows)| change.kind == Kind::ResultsChanged && !rows.is_empty())
            .count();
        (results, self.written(&shown, names))
    }

    fn written(&self, shown: &[&[String]], names: bool) -> String {
        let hidden = |kind: Kind| {
            self.changes
                .iter()
                .zip(shown)
                .filter(|(change, rows)| rows.is_empty() && change.kind == kind)
                .map(|(change, _)| rule_label(&change.name))
                .collect::<Vec<_>>()
        };
        let line = |text: &str, items: &[String]| {
            let count = items.len();
            let mut list = format!(": {}", escaped(&items.join(", ")));
            if !names || width(&list) > LISTED_WIDTH {
                list.clear();
            }
            (count > 0).then(|| format!("※ {text} {count}개{list}"))
        };
        let quiet = !self
            .changes
            .iter()
            .any(|change| change.kind == Kind::ResultsChanged);
        let mut parts = Vec::new();
        if quiet && self.compared > 0 {
            let compared = self.compared;
            parts.push(format!("※ 비교한 규칙 {compared}개에서 바뀐 결과 없음"));
        } else if self.is_empty() {
            parts.push("※ 규칙 파일이 바뀌지 않아 비교할 규칙이 없음".into());
        }
        let rows = shown.concat().concat();
        if !rows.is_empty() {
            parts.push(format!("{TABLE_HEADER}{}", rows.trim_end()));
        }
        let lines = [
            line(
                "결과가 바뀌었지만 한 화면에 못 넣은 규칙",
                &hidden(Kind::ResultsChanged),
            ),
            line(
                "같은 입력은 결과가 같고 달라진 입력은 비교 못 한 규칙",
                &hidden(Kind::InputsDiffer),
            ),
            line(
                "입력이 모두 달라져 비교 못 한 규칙",
                &hidden(Kind::NoSharedInput),
            ),
            line(
                "새로 생겨 이전 빌드와 비교하지 못한 규칙",
                &labels(&self.unsampled[0]),
            ),
            line(
                "없어져 새 빌드와 비교하지 못한 규칙",
                &labels(&self.unsampled[1]),
            ),
            line(
                "바뀐 생성 파일(표본 없는 변화는 표에 없음)",
                &self.generated,
            ),
        ];
        parts.extend(lines.into_iter().flatten());
        format!("{}\n", parts.join("\n\n"))
    }
}

fn rows(text: &str) -> Result<Rows> {
    let rows: Vec<Vec<Value>> =
        serde_json::from_str(text).map_err(|error| format!("A rule has no rows: {error}"))?;
    rows.into_iter()
        .map(|row| {
            let (_, args) = row.split_last().ok_or("A sampled rule row is empty")?;
            Ok((Value::Array(args.to_vec()).to_string(), row))
        })
        .collect()
}

fn change(name: &str, old: &Rows, new: &Rows) -> Option<Change> {
    let mut detail = Vec::new();
    let mut first = None;
    let mut named = Vec::new();
    let limit = result_width(name);
    let (mut shared, mut results, mut inputs) = (0usize, 0usize, 0usize);
    for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        let (was, now) = (old.get(key), new.get(key));
        shared += usize::from(was.is_some() && now.is_some());
        if was == now {
            continue;
        }
        let (_, args) = was.or(now)?.split_last()?;
        let case = case_label(name, args);
        let (was, now) = match (
            was.and_then(|row| row.last()),
            now.and_then(|row| row.last()),
        ) {
            (Some(was), Some(now)) => {
                results += 1;
                let (was, now) = differing(name, was, now);
                first.get_or_insert_with(|| (case.clone(), was.clone(), now.clone()));
                (was, now)
            }
            (was, now) => {
                inputs += 1;
                let missing = match (LISTS_ITSELF.contains(&name), was) {
                    (false, _) => "표본 없음",
                    (true, None) => "새로 생김",
                    (true, Some(_)) => "없어짐",
                };
                if missing != "표본 없음" {
                    named.push(format!("{missing}: {case}"));
                }
                let shown = |result: Option<&Value>| {
                    result.map_or(missing.into(), |result| {
                        excerpt(&result_label(name, result), 0, limit)
                    })
                };
                (shown(was), shown(now))
            }
        };
        if results + inputs <= DETAIL_ROWS {
            detail.push(row(name, &case, &was, &now));
        }
    }
    if results + inputs == 0 {
        return None;
    }
    if results + inputs > DETAIL_ROWS {
        detail.clear();
    }
    let summary = first.map(|(case, was, now)| {
        let named = named.join(", ");
        let inputs = if inputs == 0 {
            String::new()
        } else if named.is_empty() || width(&named) > CASE_WIDTH / 3 {
            format!(" · 비교 못 한 입력 {inputs}가지")
        } else {
            format!(" · {named}")
        };
        let case = if results == 1 {
            format!("{}{inputs}", excerpt(&case, 0, CASE_WIDTH * 2 / 3))
        } else {
            let case = excerpt(&case, 0, CASE_WIDTH / 2);
            format!("같은 입력 {shared}가지 중 {results}가지 바뀜{inputs} · 예: {case}")
        };
        row(name, &case, &was, &now)
    });
    Some(Change {
        name: name.into(),
        kind: match (results, shared) {
            (1.., _) => Kind::ResultsChanged,
            (0, 1..) => Kind::InputsDiffer,
            (0, 0) => Kind::NoSharedInput,
        },
        detail,
        summary,
    })
}

fn row(name: &str, case: &str, was: &str, now: &str) -> String {
    let case = excerpt(case, 0, CASE_WIDTH);
    let label = rule_label(name);
    let cells = [label.as_str(), &case, was, now].map(escaped);
    format!("| {} |\n", cells.join(" | "))
}

fn escaped(text: &str) -> String {
    let mut cell = String::new();
    for char in text.chars() {
        if "\\|`*_[]~<&".contains(char) {
            cell.push('\\');
        }
        cell.push(if char.is_control() { ' ' } else { char });
    }
    cell
}

fn differing(name: &str, was: &Value, now: &Value) -> (String, String) {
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

fn excerpt(text: &str, start: usize, limit: usize) -> String {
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
fn case_label(rule: &str, args: &[Value]) -> String {
    if rule == "workspace::judges" && args.len() == 4 && args.iter().all(|value| value.is_boolean())
    {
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

fn result_label(rule: &str, result: &Value) -> String {
    if rule == "workspace::judges"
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

type Word = fn(&str) -> &str;

fn plain(value: &Value, word: Word) -> String {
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

fn action_rule(fields: &[Value], shown: impl Fn(usize) -> bool) -> String {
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

fn action_argument(rule: &str) -> usize {
    match rule {
        "journal::advance" | "journal::refusal" | "journal::refusal_message" => 1,
        "journal::guard_meaning" => usize::MAX,
        _ => 0,
    }
}

fn word(rule: &str, action: bool) -> Word {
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

fn result_width(rule: &str) -> usize {
    if rule == ACTION_RULE {
        usize::MAX
    } else {
        RESULT_WIDTH
    }
}

fn labels(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| rule_label(name)).collect()
}

fn rule_label(rule: &str) -> String {
    match rule {
        "workspace::judges" => "평가자 자리",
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
