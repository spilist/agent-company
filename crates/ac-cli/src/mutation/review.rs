//! The daily test review: the test files changed since the registry's reviewed commit, shown
//! conservatively until a person reviews them and records the range with a reason.
use crate::docs::{test_review_advances, test_review_clear};
use serde_json::{Value, json};
use std::{path::Path, process::Command};

const MARKERS: [&str; 3] = ["#[test]", "#[tokio::test", "test("];

pub(super) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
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

fn marks(line: &str) -> bool {
    MARKERS.iter().any(|m| line.trim_start().starts_with(m))
}

/// A path that holds tests on either side, read conservatively: anything whose path names a test
/// (specs, fixtures, helpers, case runners), and Rust source with a test marker or an assertion
/// line, such as a self-test runner or a process double. A side that exists and cannot be read is
/// an error, never "no tests".
fn holds_tests(dir: &Path, sides: &[(&str, bool)], path: &str) -> Result<bool, String> {
    if path.starts_with("vendor/") {
        return Ok(false);
    }
    if path
        .split(['/', '_', '-', '.'])
        .any(|part| matches!(part, "test" | "tests" | "testing"))
        || path.ends_with("_cases.rs")
    {
        return Ok(true);
    }
    if !path.ends_with(".rs") {
        return Ok(false);
    }
    for (rev, present) in sides {
        if *present
            && git(dir, &["cat-file", "-p", &format!("{rev}:{path}")])?
                .lines()
                .any(|l| marks(l) || l.trim_start().starts_with("assert"))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) struct Listing {
    head: String,
    date: String,
    files: Vec<Value>,
    /// Entries of `test_review.carried` that still count as unreviewed at `head`.
    open: usize,
    carried: Vec<Value>,
}

/// Candidates a past review listed but did not settle stay in `test_review.carried`, so the next
/// review still sees them after `reviewed` moved past the change that introduced them. Each entry
/// names a `path` and the `needle` line it pins (`count` times, default once) and the `owner` and
/// `source` of the open question. At `head` an entry is `open` while its line is present, `kept`
/// while a reason records that the line is a real boundary, `settled` only when the line is gone
/// and a recorded `settled` reason says why, and `changed` when the line or file is gone without
/// that record. Everything but `kept` and `settled` counts as unreviewed; `carried_unlocated`
/// counts candidates a review could not point at a line. A malformed entry is an error, so the
/// reading is unknown instead of zero.
fn carried(dir: &Path, review: &Value, head: &str) -> Result<(usize, Vec<Value>), String> {
    let mut open = review["carried_unlocated"].as_u64().map_or(
        if review.get("carried_unlocated").is_none_or(Value::is_null) {
            Ok(0)
        } else {
            Err("test_review.carried_unlocated is not a count".to_owned())
        },
        |n| Ok(n as usize),
    )?;
    let entries = match &review["carried"] {
        Value::Null => return Ok((open, vec![])),
        Value::Array(entries) => entries,
        _ => return Err("test_review.carried is not a list".into()),
    };
    let mut rows = vec![];
    for entry in entries {
        let text = |key: &str| entry[key].as_str().filter(|t| !t.trim().is_empty());
        let (Some(path), Some(needle)) = (text("path"), text("needle")) else {
            return Err("a test_review.carried entry lacks path or needle".into());
        };
        let want = entry["count"].as_u64().unwrap_or(1) as usize;
        let found = match git(dir, &["cat-file", "-e", &format!("{head}:{path}")]) {
            Err(_) => None,
            Ok(_) => Some(
                git(dir, &["cat-file", "-p", &format!("{head}:{path}")])?
                    .matches(needle)
                    .count(),
            ),
        };
        let status = match (found, text("kept"), text("settled")) {
            (Some(n), Some(_), _) if n == want => "kept",
            (Some(n), None, _) if n == want => "open",
            (Some(0), _, Some(_)) => "settled",
            _ => "changed",
        };
        if matches!(status, "open" | "changed") {
            open += 1;
        }
        rows.push(json!({"path":path,"needle":needle,"status":status,"owner":entry["owner"],"source":entry["source"]}));
    }
    Ok((open, rows))
}

/// The range from the reviewed commit to `to`, which must lie on the checked-out history.
fn changed(dir: &Path, review: &Value, reviewed: &str, to: &str) -> Result<Listing, String> {
    git(dir, &["cat-file", "-e", &format!("{reviewed}^{{commit}}")])?;
    let head = git(dir, &["rev-parse", "--verify", &format!("{to}^{{commit}}")])?
        .trim()
        .to_owned();
    git(dir, &["merge-base", "--is-ancestor", reviewed, &head])
        .map_err(|_| format!("{reviewed} is not an ancestor of {head}"))?;
    git(dir, &["merge-base", "--is-ancestor", &head, "HEAD"])
        .map_err(|_| format!("{head} is not an ancestor of HEAD"))?;
    // Both ends' dates, so a backlog of several days never reads as one day's change.
    let day = |rev: &str| -> Result<String, String> {
        Ok(git(dir, &["show", "-s", "--format=%cs", rev])?
            .trim()
            .to_owned())
    };
    let date = format!("{} to {}", day(reviewed)?, day(&head)?);
    let listing = git(
        dir,
        &[
            "diff",
            "--name-status",
            "--no-renames",
            "-z",
            reviewed,
            &head,
        ],
    )?;
    let fields: Vec<_> = listing.split('\0').filter(|f| !f.is_empty()).collect();
    let mut files = vec![];
    for pair in fields.chunks(2) {
        let [status, path] = pair else {
            return Err("unreadable git diff listing".into());
        };
        let sides = [
            (reviewed, !status.starts_with('A')),
            (head.as_str(), !status.starts_with('D')),
        ];
        if !holds_tests(dir, &sides, path)? {
            continue;
        }
        let diff = git(
            dir,
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "-U0",
                reviewed,
                &head,
                "--",
                path,
            ],
        )?;
        let count = |sign: char| {
            diff.lines()
                .filter(|l| !l.starts_with("+++") && !l.starts_with("---"))
                .filter_map(|l| l.strip_prefix(sign))
                .filter(|l| marks(l))
                .count()
        };
        files.push(json!({"file":path,"status":status,"tests_added":count('+'),"tests_removed":count('-')}));
    }
    let (open, carried) = carried(dir, review, &head)?;
    Ok(Listing {
        head,
        date,
        files,
        open,
        carried,
    })
}

/// One line the workspace accepts as a reading summary, whatever a cause contains.
fn line(text: String) -> String {
    let mut chars = text.chars().map(|c| {
        if c.is_control() || crate::workspace::duty::generated::hidden(c) {
            ' '
        } else {
            c
        }
    });
    let mut text: String = chars.by_ref().take(280).collect();
    if chars.next().is_some() {
        text.pop();
        text.push('…');
    }
    text.trim().to_owned()
}

fn short(commit: &str) -> String {
    commit.chars().take(8).collect()
}

/// Count content edits to the current lifetime of each path, oldest first.
/// Raw records keep mode-only changes out and paths separate even with embedded newlines.
fn repeated(dir: &Path, head: &str) -> Result<(String, Value), String> {
    let log = git(
        dir,
        &[
            "log",
            "--first-parent",
            "--reverse",
            "-40",
            "--format=%H",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--no-ext-diff",
            head,
            "--",
        ],
    )?;
    if !log.ends_with('\0') {
        return Err("unterminated git log".into());
    }
    let mut fields = log.split_terminator('\0');
    let mut commits = Vec::new();
    let mut edits = std::collections::BTreeMap::new();
    while let Some(field) = fields.next() {
        let field = field.trim_start();
        if field.len() == head.len() && field.bytes().all(|c| c.is_ascii_hexdigit()) {
            commits.push(field);
            continue;
        }
        let raw: Vec<_> = field.split_whitespace().collect();
        let [old, new, before, after, status] = raw.as_slice() else {
            return Err("invalid git log record".into());
        };
        let path = fields.next().ok_or("missing git log path")?;
        let source = (path.starts_with("src/")
            || path.starts_with("crates/") && path.contains("/src/"))
            && path.ends_with(".rs")
            || path.starts_with("web/src/") && (path.ends_with(".ts") || path.ends_with(".svelte"))
            || path.ends_with(".lean")
            || path.ends_with(".tla");
        if !source
            || path.split('/').any(|part| part == "node_modules")
            || path
                .split(['/', '.', '_', '-'])
                .any(|s| matches!(s, "vendor" | "generated" | "gen"))
        {
            continue;
        }
        if *status != "M" || !old.starts_with(":100") || !new.starts_with("100") {
            edits.remove(path);
        } else if before != after {
            let commit = *commits.last().ok_or("missing git log commit")?;
            let entry = edits.entry(path).or_insert((0, commit));
            *entry = (entry.0 + 1, commit);
        }
    }
    if commits.last() != Some(&head) {
        return Err("incomplete git log".into());
    }
    let n = commits.len();
    let mut detail = json!({"commits":n,"oldest":commits[0],"head":head});
    let prefix = format!("{n} first-parent commits");
    // Reverse lexical order so the last maximum is the smallest path.
    let summary = match edits.into_iter().rev().max_by_key(|(_, (count, _))| *count) {
        Some((path, (count, latest))) if count >= 2 => {
            detail["repeat"] = json!({"path":path,"edits":count,"latest":latest});
            format!(
                "{prefix}, {count} edits (latest {}) {path:?}",
                short(latest)
            )
        }
        _ => format!("{prefix}, no repeated source edits detected"),
    };
    Ok((summary, detail))
}

fn observe(dir: &Path, review: &Value, to: &str) -> Result<Listing, String> {
    let reviewed = review["reviewed"]
        .as_str()
        .filter(|r| !r.trim().is_empty())
        .ok_or("no test_review.reviewed in tools/mutation/registry.json")?;
    changed(dir, review, reviewed, to)
}

/// The reading for the range up to `to` (HEAD for the daily run), the report section, and the
/// listing when it could be observed.
pub(super) fn review(dir: &Path, registry: &Value, to: &str) -> (Value, Value, Option<Listing>) {
    let review = &registry["test_review"];
    let reviewed = review["reviewed"].as_str();
    let result = observe(dir, review, to);
    let unreviewed = result.as_ref().map_or(0, |l| l.files.len() + l.open);
    let clear = test_review_clear(result.is_ok(), unreviewed as u64);
    let listing = match result {
        Err(cause) => {
            let summary = line(format!("Test review not observed: {cause}."));
            return (
                json!({"subject":"mutation test review","level":"unknown","summary":summary}),
                json!({"state":"unobserved","reviewed":reviewed,"cause":cause}),
                None,
            );
        }
        Ok(listing) => listing,
    };
    let span = format!(
        "{}..{} ({})",
        short(reviewed.unwrap_or("")),
        short(&listing.head),
        listing.date
    );
    let last = review["history"].as_array().and_then(|h| h.last()).map_or(
        "no review recorded yet".to_owned(),
        |h| {
            format!(
                "last reviewed {:.10} through {}",
                h["date"].as_str().unwrap_or("?"),
                short(h["to"].as_str().unwrap_or("?"))
            )
        },
    );
    let sum = |key: &str| {
        listing
            .files
            .iter()
            .map(|f| f[key].as_u64().unwrap_or(0))
            .sum::<u64>()
    };
    let carried = |status: &str| {
        listing
            .carried
            .iter()
            .filter(|c| c["status"] == status)
            .count()
    };
    let (level, state, summary) = if clear {
        (
            "ok",
            "unchanged",
            format!("No test candidates detected in {span}; {last}."),
        )
    } else {
        (
            "attention",
            "to_review",
            format!(
                "{unreviewed} unreviewed test candidates in {span}: {} changed files (+{} -{} markers), carried {} open {} changed {} unlocated; {last}; ac mutation review.",
                listing.files.len(),
                sum("tests_added"),
                sum("tests_removed"),
                carried("open"),
                carried("changed"),
                listing.open - carried("open") - carried("changed")
            ),
        )
    };
    let (note, history) = repeated(dir, &listing.head)
        .unwrap_or_else(|cause| ("Source edits unknown".to_owned(), json!({"cause":cause})));
    let summary = format!("{summary} {note}");
    let detail = json!({"state":state,"reviewed":reviewed,"head":listing.head,"files":listing.files,"carried":listing.carried,"source_edits":history});
    (
        json!({"subject":"mutation test review","level":level,"summary":line(summary)}),
        detail,
        Some(listing),
    )
}

/// `ac mutation review --advance REASON [--to COMMIT]`: records an explicit review of the range up
/// to COMMIT (HEAD by default) with its reason, and only then moves the reviewed commit there;
/// keys are written sorted.
pub(super) fn advance(
    dir: &Path,
    registry: &Path,
    reason: &str,
    to: &str,
    today: &str,
) -> super::Result<Value> {
    let mut data: Value = serde_json::from_slice(&std::fs::read(registry)?)?;
    let result = observe(dir, &data["test_review"], to);
    let reasoned = !reason.trim().is_empty() && !reason.starts_with("--");
    let allowed = test_review_advances(result.is_ok(), reasoned);
    let listing = result.map_err(|cause| format!("refusing: {cause}"))?;
    if !allowed {
        return Err(
            "refusing: a review needs a reason naming what was removed, rewritten or kept".into(),
        );
    }
    let review = &mut data["test_review"];
    let entry = json!({"from":review["reviewed"],"to":listing.head,"date":today,"files":listing.files.len(),"reason":reason.trim()});
    match review["history"].as_array_mut() {
        Some(history) => history.push(entry),
        None => review["history"] = json!([entry]),
    }
    review["reviewed"] = listing.head.into();
    let mut bytes = serde_json::to_vec_pretty(&data)?;
    bytes.push(b'\n');
    super::atomic(registry, &bytes)?;
    Ok(data)
}
