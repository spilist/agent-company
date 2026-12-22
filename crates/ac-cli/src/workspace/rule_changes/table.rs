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
    summary: Vec<String>,
    actions: Vec<String>,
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
        .sort_by_key(|c| (c.name != ACTION_RULE, c.names_only(), c.kind));
    let mut phone = section.fit();
    if !fits_phone(&phone) {
        phone = section.compact();
    }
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

    fn fit(&self) -> String {
        let mut shown: Vec<&[String]> = vec![&[]; self.changes.len()];
        let opened: [fn(&Change) -> &[String]; 2] =
            [|change| &change.summary, |change| &change.detail];
        let (mut left_out, mut unshown) = (false, false);
        for (pass, rows) in opened.into_iter().enumerate() {
            for (at, change) in self.changes.iter().enumerate() {
                if left_out && change.names_only() || unshown && change.actions.is_empty() {
                    continue;
                }
                let rows = rows(change);
                let least = if pass == 0 { 1 } else { rows.len().max(1) };
                for count in (least..=rows.len()).rev() {
                    let kept = std::mem::replace(&mut shown[at], &rows[..count]);
                    if fits_phone(&self.written(&shown, false)) {
                        break;
                    }
                    shown[at] = kept;
                }
                left_out |= shown[at].len() < change.summary.len() && !change.names_only();
                unshown |= shown[at].len() < change.actions.len();
            }
        }
        self.written(&shown, false)
    }

    fn compact(&self) -> String {
        let none: Vec<&[String]> = vec![&[]; self.changes.len()];
        let results = |change: &Change| change.kind == Kind::ResultsChanged;
        let quiet = self.compared > 0 && !self.changes.iter().any(results);
        let compared = self.compared;
        let quiet = quiet.then(|| format!("※ 비교한 규칙 {compared}개에서 바뀐 결과 없음"));
        let files = self.generated.len();
        let files = (files > 0).then(|| format!("※ 표에서 비교하지 않은 생성 파일 {files}개"));
        let parts: Vec<String> = [quiet, self.one_note(&none), files]
            .into_iter()
            .flatten()
            .collect();
        format!("{}\n", parts.join("\n\n"))
    }

    fn whole(&self) -> String {
        let none: Vec<&[String]> = vec![&[]; self.changes.len()];
        let long = self.written(&none, true).len() > WHOLE_BYTES / 2;
        let all = self.changes.len();
        let mut left =
            WHOLE_BYTES.saturating_sub(self.written(&none, !long).len() + 200 + 30 * all.min(40));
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
                    let label = rule_label(&change.name);
                    cut.push(format!("{label} {}행", rows.len() - taken));
                }
                &rows[..taken]
            })
            .collect();
        let mut text = self.written(&shown, !long);
        if !cut.is_empty() {
            let cut = match cut.len() {
                ..40 => all_of(&cut),
                _ => some_of(&cut),
            };
            text.push_str(&format!("\n※ 크기 한도로 뺀 행: {cut}\n"));
        }
        text
    }

    fn one_note(&self, shown: &[&[String]]) -> Option<String> {
        let mut uncompared: usize = self.unsampled.iter().map(Vec::len).sum();
        let (mut changed, mut named) = (0, Vec::new());
        for (change, rows) in self.changes.iter().zip(shown) {
            if !change.actions.is_empty() {
                named.extend(change.actions.iter().skip(rows.len()).cloned());
            } else if rows.is_empty() && change.all.is_empty() {
                uncompared += 1;
            } else if rows.is_empty() {
                changed += 1;
            }
        }
        if changed > 0 {
            named.push(format!("바뀐 규칙 {changed}개"));
        }
        if uncompared > 0 {
            named.push(format!("비교하지 못한 규칙 {uncompared}개"));
        }
        let listed = named.join(", ");
        (!named.is_empty()).then(|| format!("※ {listed}는 Whole table에 적음"))
    }

    fn written(&self, shown: &[&[String]], whole: bool) -> String {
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
            if !whole && width(&list) > LISTED_WIDTH {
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
        let actions = self.changes.iter().any(|c| !c.actions.is_empty());
        if !whole
            && (!rows.is_empty() || actions)
            && let Some(note) = self.one_note(shown)
        {
            parts.push(note);
            if self.constants.iter().any(|value| value.contains('→')) {
                parts.extend(self.uncompared(some_of));
            }
            return format!("{}\n", parts.join("\n\n"));
        }
        let unsaid: Vec<String> = self
            .changes
            .iter()
            .zip(shown)
            .filter(|(c, rows)| c.unseen && !rows.is_empty() && rows.first() != c.summary.first())
            .map(|(change, _)| rule_label(&change.name))
            .collect();
        let lines = [
            line("달라진 입력은 비교 못 한 규칙", &unsaid),
            line(
                if whole {
                    "결과가 바뀌었지만 크기 한도로 못 넣은 규칙"
                } else {
                    "결과가 바뀌었지만 한 화면에 못 넣은 규칙"
                },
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
    let (mut moved, mut fresh) = (Vec::new(), Vec::new());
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
                let cells = action_cells(was, now);
                let (was, now) = differing(name, was, now);
                let cells = cells.unwrap_or_else(|| (was.clone(), now.clone()));
                moved.push((case.clone(), cells.0, cells.1));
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
                if name == ACTION_RULE {
                    let cell = |result: Option<&Value>, other: &str| {
                        result.map_or(other.into(), action_course)
                    };
                    fresh.push((case.clone(), cell(was, missing), cell(now, missing)));
                }
                listed.push((case, shown(was), shown(now)));
                continue;
            }
        };
        detail.push((case, was, now));
    }
    moved.append(&mut fresh);
    if results + inputs == 0 {
        return None;
    }
    let unseen = inputs > listed.len();
    detail.append(&mut listed);
    let all = marked(name, &detail);
    let detail = if name == ACTION_RULE || detail.len() > DETAIL_ROWS || unseen && results == 1 {
        Vec::new()
    } else {
        all.clone()
    };
    let first = first.filter(|_| name != ACTION_RULE);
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
        row(name, &escaped(&excerpt(&case, 0, CASE_WIDTH)), &was, &now)
    });
    let (actions, summary) = if name == ACTION_RULE {
        let short = |(case, was, now): &(String, String, String)| {
            (case.clone(), row(name, &escaped(case), was, now))
        };
        moved.iter().map(short).unzip()
    } else {
        (Vec::new(), summary.into_iter().collect())
    };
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
        actions,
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
