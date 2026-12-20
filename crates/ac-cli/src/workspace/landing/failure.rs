use super::{Work, bounded, github::GitHub, manual::REPO, oid};
use crate::storage::digest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::Path, process::Command, time::Duration};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) struct Site {
    path: String,
    line: usize,
    blob: String,
    test: String,
    assertion: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Failure {
    pub work: Work,
    pub site: Site,
    pub run: u64,
    pub attempt: u64,
    job: u64,
    base: String,
    head: String,
}

pub(super) fn rust_job(run: &Value, data: &Value) -> Option<(u64, u64)> {
    let id = run["id"].as_u64().filter(|n| *n > 0)?;
    let attempt = run["run_attempt"].as_u64().filter(|n| *n > 0)?;
    let head = run["head_sha"].as_str().filter(|s| oid(s))?;
    let jobs = data["jobs"].as_array()?;
    if data["total_count"] != jobs.len() || jobs.len() != 6 {
        return None;
    }
    for name in ["plan", "docs", "web", "formal", "rust", "verify"] {
        let job = jobs.iter().find(|j| j["name"] == name)?;
        let failed = matches!(name, "rust" | "verify");
        if job["run_id"] != id
            || job["run_attempt"] != attempt
            || job["head_sha"] != head
            || job["status"] != "completed"
            || job["conclusion"] != if failed { "failure" } else { "success" }
        {
            return None;
        }
    }
    let rust = jobs.iter().find(|j| j["name"] == "rust")?;
    let mut failed = rust["steps"]
        .as_array()?
        .iter()
        .filter(|s| s["conclusion"] != "success");
    let step = failed.next()?;
    (step["name"] == "Hooks, Rust tests and native observers"
        && step["status"] == "completed"
        && step["conclusion"] == "failure"
        && failed.next().is_none())
    .then_some((rust["id"].as_u64().filter(|n| *n > 0)?, attempt))
}

fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .arg("--no-replace-objects")
        .args(args);
    String::from_utf8(bounded(command, &[]).ok()?).ok()
}

fn blob(repo: &Path, rev: &str, path: &str) -> Option<String> {
    if !oid(rev) {
        return None;
    }
    let id = git(repo, &["rev-parse", "--verify", &format!("{rev}:{path}")])?;
    oid(id.trim()).then(|| id.trim().to_owned())
}

fn unique<'a>(lines: &'a [&str], prefix: &str) -> Option<&'a str> {
    let mut matches = lines.iter().filter_map(|s| s.strip_prefix(prefix));
    let single = matches.next()?;
    matches.next().is_none().then_some(single)
}

fn expectation(line: &str) -> Option<&str> {
    let call = line
        .trim()
        .strip_prefix("assert_eq!(")?
        .strip_suffix(");")?;
    Some(call.rsplit_once(',')?.1.trim()).filter(|value| !value.is_empty())
}

impl Site {
    pub(super) fn location(&self) -> String {
        format!("{} ({}:{})", self.test, self.path, self.line)
    }

    fn parse(repo: &Path, tree: &str, base: &str, log: &str) -> Option<Self> {
        let lines: Vec<_> = log
            .lines()
            .map(|line| {
                line.split_once(' ')
                    .filter(|(stamp, _)| stamp.ends_with('Z') && stamp.contains('T'))
                    .map_or(line, |(_, rest)| rest)
            })
            .collect();
        let summary = unique(&lines, "test result: FAILED. ")?;
        if !summary.contains(" passed; 1 failed;") {
            return None;
        }
        let test = unique(&lines, "---- ")?.strip_suffix(" stdout ----")?;
        if test.is_empty()
            || test.len() > 256
            || !test
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':'))
        {
            return None;
        }
        let mut failed = lines
            .iter()
            .filter(|s| s.starts_with("test ") && s.ends_with(" ... FAILED"));
        if *failed.next()? != format!("test {test} ... FAILED") || failed.next().is_some() {
            return None;
        }
        let prefix = format!("thread '{test}' ");
        let mut panics = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.starts_with(&prefix));
        let (i, _) = panics.next()?;
        if panics.next().is_some() {
            return None;
        }
        let (_, at) = lines[i].split_once(" panicked at ")?;
        let mut parts = at.strip_suffix(':')?.rsplitn(3, ':');
        let column = parts.next()?.parse::<usize>().ok()?;
        let line = parts.next()?.parse::<usize>().ok()?;
        let file = parts.next()?;
        if column == 0
            || line == 0
            || !file.ends_with(".rs")
            || file.len() > 256
            || file.split('/').any(|s| matches!(s, "" | "." | ".."))
            || !file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'/' | b'.'))
        {
            return None;
        }
        let assertion = lines.get(i + 1..i + 4)?;
        if assertion[0] != "assertion `left == right` failed"
            || !assertion[1].trim_start().starts_with("left: ")
            || !assertion[2].trim_start().starts_with("right: ")
        {
            return None;
        }
        let path = if file.starts_with("src/") {
            format!("vendor/overlord/{file}")
        } else {
            file.to_owned()
        };
        let blob_id = blob(repo, tree, &path)?;
        if blob(repo, base, &path)? != blob_id {
            return None;
        }
        let source = git(repo, &["cat-file", "blob", &blob_id])?;
        let mut source = source.lines();
        let mut symbol = None;
        for l in source.by_ref().take(line - 1) {
            if let Some(name) = l.trim_start().strip_prefix("fn ") {
                symbol = name.split_once('(').map(|pair| pair.0);
            }
        }
        if symbol != test.rsplit("::").next() || expectation(source.next()?).is_none() {
            return None;
        }
        Some(Self {
            path,
            line,
            blob: blob_id,
            test: test.into(),
            assertion: digest(assertion.join("\n").as_bytes()),
        })
    }

    pub(super) fn changes(&self, repo: &Path, base: &str, target: &str) -> bool {
        self.changed_blob(repo, base, target).is_some()
    }

    fn changed_blob(&self, repo: &Path, base: &str, target: &str) -> Option<()> {
        if blob(repo, base, &self.path)? != self.blob {
            return None;
        }
        let new = blob(repo, target, &self.path)?;
        if new == self.blob {
            return None;
        }
        let diff = git(
            repo,
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "-U0",
                &self.blob,
                &new,
            ],
        )?;
        let original = git(repo, &["cat-file", "blob", &self.blob])?;
        let before = original.lines().nth(self.line.checked_sub(1)?)?;
        let expected = expectation(before)?;
        let function = format!("fn {}(", self.test.rsplit("::").next()?);
        let updated = git(repo, &["cat-file", "blob", &new])?;
        let mut lines = updated.lines();
        let mut tagged = false;
        let mut ignored = false;
        let mut enabled = false;
        for line in lines.by_ref() {
            if line.trim_start().starts_with(&function) {
                enabled = tagged && !ignored;
                break;
            }
            if line.trim_start().starts_with("#[") {
                tagged |= line.trim() == "#[test]";
                ignored |= line.contains("ignore");
            } else {
                tagged = false;
                ignored = false;
            }
        }
        if !enabled {
            return None;
        }
        let body: Vec<_> = lines.take_while(|line| *line != "}").collect();
        let changed = diff.split("\n@@ -").skip(1).any(|s| {
            let Some((range, _)) = s.split_once(" +") else {
                return false;
            };
            let (start, size) = range.split_once(',').unwrap_or((range, "1"));
            let (Ok(start), Ok(size)) = (start.parse::<usize>(), size.parse::<usize>()) else {
                return false;
            };
            (start..start.saturating_add(size)).contains(&self.line)
                && s.lines().filter_map(|l| l.strip_prefix('+')).any(|line| {
                    expectation(line) == Some(expected) && line != before && body.contains(&line)
                })
        });
        changed.then_some(())
    }
}

pub(super) fn diagnose(
    gh: &GitHub,
    repo: &Path,
    work: &Work,
    base: &str,
    head: &str,
    tree: &str,
    facts: &Value,
) -> Option<Failure> {
    let job = facts["failed_job"].as_u64().filter(|n| *n > 0)?;
    let run = facts["run_id"].as_str()?.parse().ok()?;
    let attempt = facts["attempt"].as_u64()?;
    let mut cmd = Command::new(gh.executable);
    cmd.args([
        "api",
        "--hostname",
        "github.com",
        "--method",
        "GET",
        &format!("repos/{REPO}/actions/jobs/{job}/logs"),
    ]);
    let bytes = super::bounded::limited(cmd, &[], Duration::from_secs(15), true, 4 << 20).ok()?;
    let site = Site::parse(repo, tree, base, std::str::from_utf8(&bytes).ok()?)?;
    Some(Failure {
        work: work.clone(),
        site,
        run,
        attempt,
        job,
        base: base.into(),
        head: head.into(),
    })
}

#[cfg(test)]
#[path = "failure_tests.rs"]
mod tests;
