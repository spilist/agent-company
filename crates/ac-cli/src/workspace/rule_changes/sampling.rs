use super::presence::{Consumer, Side};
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

pub(super) fn samples(
    worktree: &Path,
    specs: &[Spec],
    consumers: &[Consumer],
    side: Side,
) -> Result<Value> {
    let mut samples = Vec::new();
    for spec in specs {
        samples.extend(cases(worktree, spec, "cases")?);
        if spec.receipts {
            samples.extend(cases(worktree, spec, "receipt-cases")?);
        }
        if spec.executable == "journalspec" && !consumers.is_empty() {
            samples.extend(consumer_cases(worktree, consumers, side)?);
        }
    }
    Ok(Value::Array(samples))
}

pub(super) fn consumer_cases(
    worktree: &Path,
    consumers: &[Consumer],
    side: Side,
) -> Result<Vec<Value>> {
    consumers
        .iter()
        .enumerate()
        .map(|(index, consumer)| {
            let result = if consumer.present(side) {
                let source =
                    fs::read_to_string(worktree.join(&consumer.path)).map_err(|error| {
                        format!(
                            "Cannot read generated-rule consumer {}: {error}",
                            consumer.path
                        )
                    })?;
                Value::String(normalize_consumer(&source))
            } else {
                Value::Null
            };
            Ok(json!([
                format!("generated-output::consumers::consumer_{index}"),
                [[result]]
            ]))
        })
        .collect()
}

pub(super) fn normalize_consumer(source: &str) -> String {
    let chars = source.chars().collect::<Vec<_>>();
    let mut output = String::new();
    let mut index = 0;
    let mut space = false;
    let mut block_depth = 0;
    let mut line_comment = false;
    let mut after_block = false;
    let mut string = false;
    while index < chars.len() {
        let char = chars[index];
        if line_comment {
            index += 1;
            if char == '\n' {
                line_comment = false;
                space = true;
            }
            continue;
        }
        if block_depth > 0 {
            if char == '/' && chars.get(index + 1) == Some(&'*') {
                block_depth += 1;
                index += 2;
            } else if char == '*' && chars.get(index + 1) == Some(&'/') {
                block_depth -= 1;
                index += 2;
                after_block = block_depth == 0;
            } else {
                index += 1;
            }
            continue;
        }
        if string {
            output.push(char);
            index += 1;
            if char == '\\' && index < chars.len() {
                output.push(chars[index]);
                index += 1;
            } else if char == '"' {
                string = false;
            }
            continue;
        }
        if after_block {
            after_block = false;
            if !space
                && output.chars().next_back().is_some_and(is_identifier)
                && is_identifier(char)
            {
                space = true;
            }
        }
        if char == '/' && chars.get(index + 1) == Some(&'/') {
            line_comment = true;
            index += 2;
        } else if char == '/' && chars.get(index + 1) == Some(&'*') {
            block_depth = 1;
            index += 2;
        } else if char == '"' {
            if space && !output.is_empty() {
                output.push(' ');
            }
            space = false;
            output.push(char);
            index += 1;
            string = true;
        } else if char.is_whitespace() {
            space = true;
            index += 1;
        } else {
            if space && !output.is_empty() {
                output.push(' ');
            }
            space = false;
            output.push(char);
            index += 1;
        }
    }
    output
}

fn is_identifier(char: char) -> bool {
    char.is_alphanumeric() || char == '_'
}

pub(super) fn references_generated(source: &str) -> bool {
    let code = consumer_code(source);
    code.contains("generated::") || code.contains("generated as ")
}

pub(super) fn consumer_code(source: &str) -> String {
    let normalized = normalize_consumer(source);
    let mut code = String::new();
    let mut chars = normalized.chars();
    let mut string = false;
    while let Some(char) = chars.next() {
        if string {
            if char == '\\' {
                chars.next();
            } else if char == '"' {
                string = false;
            }
        } else if char == '"' {
            string = true;
            code.push(' ');
        } else {
            code.push(char);
        }
    }
    code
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
