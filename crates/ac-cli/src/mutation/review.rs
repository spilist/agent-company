//! The daily test review: tests new or changed since the registry's reviewed commit, and the
//! candidates among them that a person judges before the reviewed commit may advance.
use crate::docs::test_review_clear;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    process::Command,
};

/// Assertion forms that pin an absence: nothing is shown, returned or present.
const ABSENT: [&str; 7] = [
    "assert!(!",
    "assert_ne!(",
    ".is_none()",
    ".is_empty())",
    ".not.to",
    "toHaveCount(0)",
    "toBeHidden(",
];

struct Test {
    name: String,
    body: String,
    asserts: BTreeSet<String>,
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().next().unwrap_or("git failed").to_owned());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

fn marker(line: &str, spec: bool) -> bool {
    let line = line.trim_start();
    if spec {
        line.starts_with("test(") || line.starts_with("test.only(")
    } else {
        line.starts_with("#[test]") || line.starts_with("#[tokio::test")
    }
}

fn header(lines: &[&str], i: usize, spec: bool) -> Option<String> {
    if !marker(lines[i], spec) {
        return None;
    }
    if spec {
        let rest = lines[i].trim_start().split_once('(')?.1.trim_start();
        let quote = rest.chars().next().filter(|c| "'\"`".contains(*c))?;
        let name = &rest[1..];
        return Some(name[..name.find(quote)?].to_owned());
    }
    lines[i..lines.len().min(i + 4)].iter().find_map(|l| {
        let after = l.split_once("fn ")?.1;
        Some(after[..after.find('(')?].trim().to_owned())
    })
}

/// Each assertion statement of a test's text, from its macro or `expect(` to the `;`, without
/// whitespace.
fn assertions(body: &str, spec: bool) -> BTreeSet<String> {
    let starts: &[&str] = if spec {
        &["expect("]
    } else {
        &["assert!(", "assert_eq!(", "assert_ne!("]
    };
    let mut found = BTreeSet::new();
    for start in starts {
        for (at, _) in body.match_indices(start) {
            let before = body[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            let mut depth = 0i64;
            let end = body[at..]
                .char_indices()
                .find(|&(_, c)| {
                    depth += match c {
                        '(' | '[' | '{' => 1,
                        ')' | ']' | '}' => -1,
                        _ => 0,
                    };
                    depth < 0 || (depth == 0 && c == ';')
                })
                .map_or(body.len(), |(i, _)| at + i);
            found.insert(body[at..end].split_whitespace().collect());
        }
    }
    found
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Each test with its whitespace-free text and the number of test markers, so that a marker the
/// reader could not follow is reported rather than skipped. A test ends on its own line when that
/// line closes it, else at the first closing brace at its marker's indentation (as rustfmt and
/// the spec formatter lay it out), else before the next marker; braces inside strings never count.
fn tests(text: &str, spec: bool) -> (Vec<Test>, usize) {
    let lines: Vec<_> = text.lines().collect();
    let markers = lines.iter().filter(|l| marker(l, spec)).count();
    let (mut found, mut i) = (vec![], 0);
    while i < lines.len() {
        let Some(name) = header(&lines, i, spec) else {
            i += 1;
            continue;
        };
        let alone = lines[i].contains('{') && lines[i].trim_end().ends_with(['}', ';', ')']);
        let end = if alone {
            i
        } else {
            let close = (i + 1..lines.len()).find(|&j| {
                marker(lines[j], spec)
                    || (lines[j].trim_start().starts_with('}')
                        && indent(lines[j]) == indent(lines[i]))
            });
            match close {
                Some(j) if marker(lines[j], spec) => j - 1,
                Some(j) => j,
                None => lines.len() - 1,
            }
        };
        let body: String = lines[i..=end].concat().split_whitespace().collect();
        let asserts = assertions(&lines[i..=end].join(" "), spec);
        found.push(Test {
            name,
            body,
            asserts,
        });
        i = end + 1;
    }
    (found, markers)
}

fn source(path: &str) -> Option<bool> {
    if path.starts_with("vendor/") {
        None
    } else if path.ends_with(".spec.ts") {
        Some(true)
    } else {
        path.ends_with(".rs").then_some(false)
    }
}

/// Why a test needs a judgment, if it does: it asserts only absences, or every assertion it makes
/// is also made by another test of the same file.
fn candidate(test: &Test, file: &[Test]) -> Option<&'static str> {
    if test.asserts.is_empty() {
        return None;
    }
    if test
        .asserts
        .iter()
        .all(|a| ABSENT.iter().any(|p| a.contains(p)))
    {
        return Some("absence-only");
    }
    file.iter()
        .any(|o| o.name != test.name && test.asserts.is_subset(&o.asserts))
        .then_some("duplicate-assertions")
}

pub(super) struct Listing {
    head: String,
    date: String,
    changed: Vec<Value>,
    removed: Vec<String>,
}

fn changed(dir: &Path, reviewed: &str) -> Result<Listing, String> {
    git(dir, &["cat-file", "-e", &format!("{reviewed}^{{commit}}")])?;
    git(dir, &["merge-base", "--is-ancestor", reviewed, "HEAD"])
        .map_err(|_| format!("{reviewed} is not an ancestor of HEAD"))?;
    let head = git(dir, &["rev-parse", "HEAD"])?.trim().to_owned();
    let date = git(dir, &["show", "-s", "--format=%cs", &head])?
        .trim()
        .to_owned();
    let listing = git(
        dir,
        &["diff", "--name-only", "--no-renames", "-z", reviewed, &head],
    )?;
    let paths: BTreeSet<_> = listing
        .split('\0')
        .filter(|p| source(p).is_some())
        .collect();
    let mut before: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut after = vec![];
    for path in paths {
        let spec = source(path) == Some(true);
        let at = |rev: &str| git(dir, &["cat-file", "-p", &format!("{rev}:{path}")]).ok();
        for test in at(reviewed).map_or(vec![], |t| tests(&t, spec).0) {
            *before.entry((test.name, test.body)).or_default() += 1;
        }
        if let Some(text) = at(&head) {
            let (found, markers) = tests(&text, spec);
            if found.len() != markers {
                return Err(format!(
                    "{path} has {markers} test markers but {} tests were read",
                    found.len()
                ));
            }
            after.push((path, found));
        }
    }
    let named: BTreeSet<_> = after
        .iter()
        .flat_map(|(_, f)| f.iter().map(|t| &t.name))
        .collect();
    let was: BTreeSet<_> = before.keys().map(|(n, _)| n.clone()).collect();
    let removed = was.iter().filter(|n| !named.contains(n)).cloned().collect();
    let mut changed = vec![];
    for (path, file) in &after {
        for test in file {
            let key = (test.name.clone(), test.body.clone());
            if let Some(n) = before.get_mut(&key).filter(|n| **n > 0) {
                *n -= 1;
                continue;
            }
            let change = if was.contains(&test.name) {
                "changed"
            } else {
                "new"
            };
            changed.push(json!({"file":path,"test":test.name,"change":change,"candidate":candidate(test, file)}));
        }
    }
    Ok(Listing {
        head,
        date,
        changed,
        removed,
    })
}

fn judged(registry: &Value, test: &Value) -> bool {
    registry["test_review"]["verdicts"]
        .as_array()
        .is_some_and(|rows| {
            rows.iter().any(|r| {
                r["file"] == test["file"]
                    && r["test"] == test["test"]
                    && r["reason"].as_str().is_some_and(|s| !s.trim().is_empty())
            })
        })
}

/// The day's reading, the report section, and the listing when it could be observed.
pub(super) fn review(dir: &Path, registry: &Value) -> (Value, Value, Option<Listing>) {
    let reviewed = registry["test_review"]["reviewed"]
        .as_str()
        .filter(|r| !r.trim().is_empty());
    let result = reviewed
        .ok_or_else(|| "no test_review.reviewed in tools/mutation/registry.json".to_owned())
        .and_then(|r| changed(dir, r));
    let short = reviewed.map_or("", |r| &r[..r.len().min(8)]);
    let listing = match result {
        Err(cause) => {
            let summary = format!("Test review not observed: {cause}.");
            let reading =
                json!({"subject":"mutation test review","level":"unknown","summary":summary});
            return (
                reading,
                json!({"state":"unobserved","reviewed":reviewed,"cause":cause}),
                None,
            );
        }
        Ok(listing) => listing,
    };
    let unjudged: Vec<_> = listing
        .changed
        .iter()
        .filter(|t| !t["candidate"].is_null() && !judged(registry, t))
        .cloned()
        .collect();
    let span = format!("{short}..{} ({})", &listing.head[..8], listing.date);
    let (level, summary) = if test_review_clear(true, unjudged.len() as u64) {
        (
            "ok",
            format!(
                "No unjudged candidate among {} tests new or changed in {span}.",
                listing.changed.len()
            ),
        )
    } else {
        (
            "attention",
            format!(
                "{} candidates await judgment among {} tests new or changed in {span}; run ac mutation review.",
                unjudged.len(),
                listing.changed.len()
            ),
        )
    };
    let state = if level == "ok" { "clear" } else { "to_judge" };
    let detail = json!({"state":state,"reviewed":reviewed,"head":listing.head,"unjudged":unjudged,"changed":listing.changed,"removed":listing.removed});
    (
        json!({"subject":"mutation test review","level":level,"summary":summary}),
        detail,
        Some(listing),
    )
}

/// Moves the reviewed commit to HEAD only when every remaining candidate has a keep reason.
pub(super) fn advance(dir: &Path, registry: &mut Value, today: &str) -> Result<(), String> {
    let (_, detail, listing) = review(dir, registry);
    let listing = listing.ok_or_else(|| format!("refusing: {}", detail["cause"]))?;
    let unjudged = detail["unjudged"].as_array().map_or(0, Vec::len);
    if !test_review_clear(true, unjudged as u64) {
        return Err(format!(
            "refusing: {unjudged} candidates have no keep reason: {}",
            detail["unjudged"]
        ));
    }
    let review = &mut registry["test_review"];
    let entry = json!({"from":review["reviewed"],"to":listing.head,"date":today,"changed":listing.changed.len(),"kept":listing.changed.iter().filter(|t| !t["candidate"].is_null()).count()});
    match review["history"].as_array_mut() {
        Some(history) => history.push(entry),
        None => review["history"] = json!([entry]),
    }
    review["reviewed"] = listing.head.into();
    review["verdicts"] = json!([]);
    Ok(())
}
