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
}

/// The range from the reviewed commit to `to`, which must lie on the checked-out history.
fn changed(dir: &Path, reviewed: &str, to: &str) -> Result<Listing, String> {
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
    Ok(Listing { head, date, files })
}

/// One line the workspace accepts as a reading summary, whatever a cause contains.
fn line(text: String) -> String {
    let text: String = text
        .chars()
        .map(|c| {
            if c.is_control() || crate::workspace::duty::generated::hidden(c) {
                ' '
            } else {
                c
            }
        })
        .take(280)
        .collect();
    text.trim().to_owned()
}

fn short(commit: &str) -> String {
    commit.chars().take(8).collect()
}

/// The reading for the range up to `to` (HEAD for the daily run), the report section, and the
/// listing when it could be observed.
pub(super) fn review(dir: &Path, registry: &Value, to: &str) -> (Value, Value, Option<Listing>) {
    let review = &registry["test_review"];
    let reviewed = review["reviewed"].as_str().filter(|r| !r.trim().is_empty());
    let result = reviewed
        .ok_or_else(|| "no test_review.reviewed in tools/mutation/registry.json".to_owned())
        .and_then(|r| changed(dir, r, to));
    let unreviewed = result.as_ref().map_or(0, |l| l.files.len());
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
                "last reviewed {} through {}",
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
    let (level, state, summary) = if clear {
        (
            "ok",
            "unchanged",
            format!("No test file changed in {span}; {last}."),
        )
    } else {
        (
            "attention",
            "to_review",
            format!(
                "{unreviewed} test files changed in {span} (+{} -{} tests) and are not reviewed; {last}; run ac mutation review.",
                sum("tests_added"),
                sum("tests_removed")
            ),
        )
    };
    let detail =
        json!({"state":state,"reviewed":reviewed,"head":listing.head,"files":listing.files});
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
    let (_, detail, listing) = review(dir, &data, to);
    let reasoned = !reason.trim().is_empty() && !reason.starts_with("--");
    if !test_review_advances(listing.is_some(), reasoned) {
        return Err(match listing {
            None => format!("refusing: {}", detail["cause"]),
            Some(_) => {
                "refusing: a review needs a reason naming what was removed, rewritten or kept"
                    .to_owned()
            }
        }
        .into());
    }
    let listing = listing.ok_or("refusing: not observed")?;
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
