use serde_json::Value;
#[cfg(test)]
use std::fs;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

mod alias_binding;
mod audit;
mod consumers;
mod generated_binding;
mod labels;
mod output_binding;
mod presence;
mod reexports;
mod render;
mod rust_outputs;
mod sampling;
mod scalar_binding;
mod test_sources;
#[cfg(test)]
mod tests;

use sampling::{check_generated, samples, worktree};

#[derive(Clone, Copy, Debug)]
struct Spec {
    root: &'static str,
    executable: &'static str,
    receipts: bool,
}

const SPECS: &[Spec] = &[
    Spec {
        root: "crates/ac-cli/src/company/spec",
        executable: "companyspec",
        receipts: false,
    },
    Spec {
        root: "crates/ac-cli/src/conversations/spec",
        executable: "conversationspec",
        receipts: false,
    },
    Spec {
        root: "crates/ac-cli/src/docs/spec",
        executable: "docspec",
        receipts: false,
    },
    Spec {
        root: "crates/ac-cli/src/issues/spec",
        executable: "issuespec",
        receipts: false,
    },
    Spec {
        root: "crates/ac-cli/src/journal/spec",
        executable: "journalspec",
        receipts: true,
    },
    Spec {
        root: "crates/ac-cli/src/slots/spec",
        executable: "slotspec",
        receipts: false,
    },
    Spec {
        root: "crates/ac-cli/src/workspace/duty/spec",
        executable: "dutyspec",
        receipts: false,
    },
    Spec {
        root: "crates/ac-cli/src/workspace/schedule/spec",
        executable: "schedulespec",
        receipts: false,
    },
];
const SHARED_SPEC: &str = "crates/ac-cli/spec";

use super::rule_decision::install_commit;
pub(super) fn evidence(repo: &Path, base: &str, commit: &str) -> super::Result<Value> {
    let (head, _) = super::landing::serial::integrate(repo, base, commit)?
        .ok_or("Cannot compare conflicting integration")?;
    let table = for_options_in(&[format!("Install {head}")], repo)?
        .flatten()
        .unwrap_or_default();
    Ok(
        serde_json::json!({"reference":format!("ac:rule-changes:{base}:{head}"),"observation":if table.is_empty() {"unchanged"} else {&table}}),
    )
}

pub(super) fn for_options_in(
    options: &[String],
    cwd: &Path,
) -> super::Result<Option<Option<String>>> {
    let Some(inputs) = inputs(options, cwd)? else {
        return Ok(None);
    };
    let Some(specs) = &inputs.specs else {
        return Ok(Some(None));
    };
    Ok(Some(compare(
        &inputs.repo,
        &inputs.base,
        &inputs.commit,
        specs,
        &inputs.consumers,
    )?))
}

struct Inputs {
    repo: PathBuf,
    base: String,
    commit: String,
    specs: Option<Vec<Spec>>,
    consumers: Vec<presence::Consumer>,
}

impl Inputs {
    #[cfg(test)]
    fn consumer_paths(&self) -> Vec<&str> {
        self.consumers
            .iter()
            .map(|consumer| consumer.path.as_str())
            .collect()
    }
}

fn inputs(options: &[String], cwd: &Path) -> super::Result<Option<Inputs>> {
    let Some(commit) = install_commit(options)? else {
        return Ok(None);
    };
    let repo = git(cwd, &["rev-parse", "--show-toplevel"])?;
    let repo = PathBuf::from(repo.trim());
    let base = git(&repo, &["rev-parse", &format!("{commit}^1")])?;
    let changed = git(
        &repo,
        &[
            "diff",
            "--no-renames",
            "--name-only",
            "-z",
            base.trim(),
            commit,
        ],
    )?;
    let changed = changed
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let workspace_output = "crates/ac-cli/src/workspace/generated.rs";
    let full_suite = changed
        .iter()
        .any(|path| generated_path(path) && path != workspace_output);
    let consumers = consumers::changed(&repo, base.trim(), commit, &changed)?;
    let mut selected = specs(&changed)?;
    if !full_suite && (!consumers.is_empty() || changed.iter().any(|path| path == workspace_output))
    {
        let selected = selected.get_or_insert_with(Vec::new);
        if !selected.iter().any(|spec| spec.executable == "journalspec") {
            selected.push(
                *SPECS
                    .iter()
                    .find(|spec| spec.executable == "journalspec")
                    .expect("the journal spec exists"),
            );
        }
    }
    let specs = if full_suite {
        Some(SPECS.to_vec())
    } else {
        selected
    };
    Ok(Some(Inputs {
        repo,
        base,
        commit: commit.to_owned(),
        specs,
        consumers,
    }))
}

pub(super) fn generated_path(path: &str) -> bool {
    path == ".github/ISSUE_TEMPLATE/Design.md"
        || path.ends_with("/generated.rs")
        || path.ends_with("_generated.rs")
        || path.ends_with("generated.ts")
        || path.contains("/generated/")
}

fn specs(changed: &[String]) -> super::Result<Option<Vec<Spec>>> {
    let lean = changed
        .iter()
        .filter(|path| {
            path.ends_with(".lean")
                && !path.contains("/spec/generated/")
                && (path.starts_with(&format!("{SHARED_SPEC}/")) || path.contains("/spec/"))
        })
        .collect::<Vec<_>>();
    let consumers = changed.iter().filter_map(|path| consumer_spec(path));
    if lean.is_empty() && consumers.clone().next().is_none() {
        return Ok(None);
    }
    if lean
        .iter()
        .any(|path| path.starts_with(&format!("{SHARED_SPEC}/")))
    {
        return Ok(Some(SPECS.to_vec()));
    }
    let mut selected: Vec<Spec> = Vec::new();
    for spec in consumers {
        if !selected
            .iter()
            .any(|found| found.executable == spec.executable)
        {
            selected.push(spec);
        }
    }
    for path in lean {
        let Some(spec) = SPECS.iter().find(|spec| {
            path.strip_prefix(spec.root)
                .is_some_and(|rest| rest.starts_with('/'))
        }) else {
            return Err(
                format!("Cannot identify the rule suite for changed Lean file {path}").into(),
            );
        };
        if !selected
            .iter()
            .any(|found| found.executable == spec.executable)
        {
            selected.push(*spec);
        }
    }
    Ok(Some(selected))
}

fn consumer_spec(path: &str) -> Option<Spec> {
    (path == "crates/ac-cli/src/company/mod.rs").then(|| SPECS[0])
}

fn compare(
    repo: &Path,
    base: &str,
    commit: &str,
    specs: &[Spec],
    consumers: &[presence::Consumer],
) -> super::Result<Option<String>> {
    let before = worktree(repo, base.trim())?;
    let after = worktree(repo, commit)?;
    for spec in specs {
        check_generated(&after.path, spec)?;
    }
    let before = samples(&before.path, specs, consumers, presence::Side::Base)?;
    let after = samples(&after.path, specs, consumers, presence::Side::Commit)?;
    render::render_changes(&before, &after)
}

fn git(cwd: &Path, args: &[&str]) -> super::Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|error| format!("Cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    String::from_utf8(output.stdout)
        .map_err(|error| format!("git returned non-UTF-8 text: {error}").into())
}
