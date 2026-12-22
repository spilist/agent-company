use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use super::super::rule_decision::{NO_RULES, TABLE_HEADER, WHOLE_TABLE, fits_phone, width};
use super::words::*;
use super::{Result, Samples};

type Rows = BTreeMap<String, Vec<Value>>;

pub(super) const RESULT_WIDTH: usize = 270;
const CASE_WIDTH: usize = 460;
const DETAIL_ROWS: usize = 12;
const WHOLE_BYTES: usize = 4000;
const LISTED_WIDTH: usize = 480;
const UNCOMPARED_WIDTH: usize = 210;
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
    all: Vec<String>,
    summary: Option<String>,
    unseen: bool,
}

impl Change {
    fn names_only(&self) -> bool {
        matches!(
            self.name.as_str(),
            "journal::action_word" | "journal::guard_meaning"
        )
    }
}

struct Section<'a> {
    changes: Vec<Change>,
    unsampled: [Vec<&'a str>; 2],
    generated: Vec<String>,
    constants: &'a [String],
    compared: usize,
}

pub(super) fn changed(
    before: &Samples,
    after: &Samples,
    generated: &[&str],
    constants: &[String],
) -> Result<String> {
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
        constants,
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
    section
        .changes
        .sort_by_key(|change| (change.names_only(), change.kind));
    let phone = [section.fit(true), section.fit(false)]
        .into_iter()
        .filter(|(_, text)| fits_phone(text))
        .reduce(|best, next| if next.0 > best.0 { next } else { best })
        .map_or_else(|| section.compact(), |(_, text)| text);
    let phone = section.with_first_condition(phone);
    let whole = section.whole();
    Ok(if phone == whole {
        phone
    } else {
        format!("{phone}{WHOLE_TABLE}{whole}")
    })
}

impl Section<'_> {
    fn is_empty(&self) -> bool {
        self.changes.is_empty()
            && self.unsampled.iter().all(Vec::is_empty)
            && self.generated.is_empty()
    }

    fn uncompared(&self, listed: fn(&[String]) -> String) -> Option<String> {
        let count = self.generated.len();
        let text = if !self.constants.is_empty() {
            let values = listed(self.constants);
            format!("※ 표에서 비교하지 않음: {values} · 바뀐 생성 파일 {count}개")
        } else if count > 0 {
            let files = listed(&self.generated);
            format!("※ 표에서 비교하지 않은 생성 파일 {count}개: {files}")
        } else {
            return None;
        };
        Some(text)
    }

    fn fit(&self, names: bool) -> (usize, String) {
        let mut shown: Vec<&[String]> = vec![&[]; self.changes.len()];
        let opened: [fn(&Change) -> &[String]; 2] =
            [|change| change.summary.as_slice(), |change| &change.detail];
        let mut left_out = false;
        for rows in opened {
            for (at, change) in self.changes.iter().enumerate() {
                if rows(change).is_empty() || left_out && change.names_only() {
                    continue;
                }
                let kept = std::mem::replace(&mut shown[at], rows(change));
                if !fits_phone(&self.written(&shown, names, false)) {
                    shown[at] = kept;
                    left_out |= kept.is_empty() && !change.names_only();
                }
            }
        }
        let results = self
            .changes
            .iter()
            .zip(&shown)
            .filter(|(change, rows)| change.kind == Kind::ResultsChanged && !rows.is_empty())
            .count();
        (results, self.written(&shown, names, false))
    }

    fn compact(&self) -> String {
        let unsampled: usize = self.unsampled.iter().map(Vec::len).sum();
        let total = self.changes.len() + unsampled;
        let (mut rows, mut shown) = (String::new(), 0);
        let mut left_out = false;
        for change in &self.changes {
            if left_out && change.names_only() {
                continue;
            }
            let Some(row) = change.summary.as_ref().or(change.detail.first()) else {
                continue;
            };
            let next = format!("{rows}{row}");
            if fits_phone(&self.brief(&next, total - shown - 1)) {
                (rows, shown) = (next, shown + 1);
            } else {
                left_out |= !change.names_only();
            }
        }
        self.brief(&rows, total - shown)
    }

    fn with_first_condition(&self, phone: String) -> String {
        let first = self.changes.first();
        let Some(first) = first.filter(|c| !c.names_only() && c.kind == Kind::ResultsChanged)
        else {
            return phone;
        };
        let label = format!("| {} |", escaped(&rule_label(&first.name)));
        let compact = self.compact();
        let better = !phone.contains(&label) && compact.contains(&label);
        if better { compact } else { phone }
    }

    fn brief(&self, rows: &str, more: usize) -> String {
        let table = (!rows.is_empty()).then(|| format!("{TABLE_HEADER}{}", rows.trim_end()));
        let more = (more > 0).then(|| format!("※ 여기에 못 넣은 규칙 {more}개 더"));
        let files = self.generated.len();
        let files = (files > 0).then(|| format!("※ 표에서 비교하지 않은 생성 파일 {files}개"));
        let results = |change: &Change| change.kind == Kind::ResultsChanged;
        let quiet = self.compared > 0 && !self.changes.iter().any(results);
        let compared = self.compared;
        let quiet = quiet.then(|| format!("※ 비교한 규칙 {compared}개에서 바뀐 결과 없음"));
        let parts: Vec<String> = [quiet, table, more, files].into_iter().flatten().collect();
        format!("{}\n", parts.join("\n\n"))
    }

    fn whole(&self) -> String {
        let none: Vec<&[String]> = vec![&[]; self.changes.len()];
        let long = self.written(&none, true, true).len() > WHOLE_BYTES / 2;
        let mut left = WHOLE_BYTES.saturating_sub(self.written(&none, true, !long).len() + 200);
        let mut cut = Vec::new();
        let shown: Vec<&[String]> = self
            .changes
            .iter()
            .map(|change| {
                let rows = change.all.as_slice();
                let taken = rows
                    .iter()
                    .take_while(|row| {
                        let fits = row.len() <= left;
                        left -= if fits { row.len() } else { left };
                        fits
                    })
                    .count();
                if taken < rows.len() {
                    let label = escaped(&rule_label(&change.name));
                    cut.push(format!("{label} {}행", rows.len() - taken));
                }
                &rows[..taken]
            })
            .collect();
        let mut text = self.written(&shown, true, !long);
        if !cut.is_empty() {
            let cut = some_of(&cut);
            text.push_str(&format!("\n※ 크기 한도로 뺀 행: {cut}\n"));
        }
        text
    }

    fn written(&self, shown: &[&[String]], names: bool, whole: bool) -> String {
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
            if !whole && (!names || width(&list) > LISTED_WIDTH) {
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
            parts.push(NO_RULES.into());
        }
        let rows = shown.concat().concat();
        if !rows.is_empty() {
            parts.push(format!("{TABLE_HEADER}{}", rows.trim_end()));
        }
        let unsaid: Vec<String> = self
            .changes
            .iter()
            .zip(shown)
            .filter(|(c, rows)| c.unseen && !rows.is_empty() && rows.first() != c.summary.as_ref())
            .map(|(change, _)| rule_label(&change.name))
            .collect();
        let lines = [
            line("새 입력은 비교 못 한 규칙", &unsaid),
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
        ];
        parts.extend(lines.into_iter().flatten());
        parts.extend(self.uncompared(if whole { all_of } else { some_of }));
        format!("{}\n", parts.join("\n\n"))
    }
}

fn all_of(items: &[String]) -> String {
    escaped(&items.join(", "))
}

fn some_of(items: &[String]) -> String {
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
    let mut listed = Vec::new();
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
                if !LISTS_ITSELF.contains(&name) {
                    continue;
                }
                let missing = if was.is_none() {
                    "새로 생김"
                } else {
                    "없어짐"
                };
                named.push(format!("{missing}: {case}"));
                let shown = |result: Option<&Value>| {
                    result.map_or(missing.into(), |result| {
                        excerpt(&result_label(name, result), 0, limit)
                    })
                };
                listed.push((case, shown(was), shown(now)));
                continue;
            }
        };
        detail.push((case, was, now));
    }
    if results + inputs == 0 {
        return None;
    }
    let unseen = inputs > listed.len();
    detail.append(&mut listed);
    let all = marked(name, &detail);
    let detail = if detail.len() > DETAIL_ROWS || unseen && results == 1 {
        Vec::new()
    } else {
        all.clone()
    };
    let summary = first.map(|(case, was, now)| {
        let (was, now) = added_or_removed(name, was, now);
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
        row(name, &escaped(&excerpt(&case, 0, CASE_WIDTH)), &was, &now)
    });
    Some(Change {
        name: name.into(),
        kind: match (results, shared) {
            (1.., _) => Kind::ResultsChanged,
            (0, 1..) => Kind::InputsDiffer,
            (0, 0) => Kind::NoSharedInput,
        },
        detail,
        all,
        summary,
        unseen,
    })
}

fn marked(name: &str, rows: &[(String, String, String)]) -> Vec<String> {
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

fn row(name: &str, case: &str, was: &str, now: &str) -> String {
    let label = escaped(&rule_label(name));
    let (was, now) = (escaped(was), changed_items(was, now));
    format!("| {label} | {case} | {was} | {now} |\n")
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
