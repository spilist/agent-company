use super::{Spec, git};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = super::super::Result<T>;

pub(super) struct Worktree {
    repo: PathBuf,
    pub(super) path: PathBuf,
}

impl Drop for Worktree {
    fn drop(&mut self) {
        if self.path.as_os_str().is_empty() {
            return;
        }
        let _ = git(
            &self.repo,
            &[
                "worktree",
                "remove",
                "--force",
                self.path.to_str().unwrap_or_default(),
            ],
        );
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub(super) fn worktree(repo: &Path, commit: &str) -> Result<Worktree> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("ac-rule-changes-{}-{stamp}", std::process::id()));
    git(
        repo,
        &[
            "worktree",
            "add",
            "--detach",
            "--quiet",
            path.to_str().ok_or("Temporary rule path is not UTF-8")?,
            commit,
        ],
    )?;
    Ok(Worktree {
        repo: repo.to_path_buf(),
        path,
    })
}

pub(super) fn samples(worktree: &Path, specs: &[Spec]) -> Result<Value> {
    let mut samples = Vec::new();
    for spec in specs {
        samples.extend(cases(worktree, spec, "cases")?);
        if spec.receipts {
            samples.extend(cases(worktree, spec, "receipt-cases")?);
        }
        if spec.executable == "journalspec" {
            samples.extend(consumer_cases(worktree)?);
        }
    }
    Ok(Value::Array(samples))
}

fn consumer_cases(worktree: &Path) -> Result<Vec<Value>> {
    super::CONSUMERS
        .iter()
        .map(|(path, suite, name)| {
            let source = fs::read_to_string(worktree.join(path))
                .map_err(|error| format!("Cannot read generated-rule consumer {path}: {error}"))?;
            Ok(json!([
                format!("generated-output::{suite}::consumer_{name}"),
                [[source]]
            ]))
        })
        .collect()
}

pub(super) fn check_generated(worktree: &Path, spec: &Spec) -> Result<()> {
    let output = Command::new(lake())
        .args(["-d", spec.root, "exe", spec.executable, "check-generated"])
        .current_dir(worktree)
        .output()
        .map_err(|error| {
            format!(
                "Cannot check generated output for {}: {error}",
                spec.executable
            )
        })?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    let detail = error.lines().rev().take(12).collect::<Vec<_>>();
    let detail = detail.into_iter().rev().collect::<Vec<_>>().join("\n");
    Err(format!(
        "Committed generated output does not match {}: {detail}",
        spec.executable
    )
    .into())
}

pub(super) fn cases(worktree: &Path, spec: &Spec, command: &str) -> Result<Vec<Value>> {
    let output = Command::new(lake())
        .args(["exe", spec.executable, command])
        .current_dir(worktree.join(spec.root))
        .output()
        .map_err(|error| format!("Cannot run Lean rule samples: {error}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        let tail = error
            .lines()
            .rev()
            .take(12)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!(
            "Cannot compare installed rule samples from {}: {tail}",
            spec.executable
        )
        .into());
    }
    let samples: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Installed rule samples are not valid JSON: {error}"))?;
    samples
        .as_array()
        .cloned()
        .ok_or_else(|| "Installed rule samples are not an array".into())
}

pub(super) fn lake() -> PathBuf {
    if Command::new("lake").arg("--version").output().is_ok() {
        return "lake".into();
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".elan/bin/lake"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| "lake".into())
}
