use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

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

pub(super) fn question(value: Option<&str>) -> super::Result<String> {
    let text = value.unwrap_or_default().to_owned();
    if text.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    Ok(text)
}

#[cfg(test)]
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
        inputs.generated,
    )?))
}

struct Inputs {
    repo: PathBuf,
    base: String,
    commit: String,
    specs: Option<Vec<Spec>>,
    generated: bool,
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
    let generated = changed.iter().any(|path| generated_path(path));
    let selected = specs(&changed)?;
    let specs = if generated {
        Some(SPECS.to_vec())
    } else {
        selected
    };
    Ok(Some(Inputs {
        repo,
        base,
        commit: commit.to_owned(),
        specs,
        generated,
    }))
}

fn generated_path(path: &str) -> bool {
    path == ".github/ISSUE_TEMPLATE/Design.md"
        || path.ends_with("/generated.rs")
        || path.ends_with("_generated.rs")
        || path.ends_with("generated.ts")
        || path.contains("/generated/")
}

pub(super) fn has_install_option(options: &[String]) -> bool {
    options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .any(valid_commit)
}

pub(super) fn prepare(
    db: &rusqlite::Connection,
    root: &Path,
    thread: &str,
    options: &[String],
) -> super::Result<Option<String>> {
    let Some(checkout) = checkout(db, thread, options)? else {
        return Ok(None);
    };
    let Some(inputs) = inputs(options, &checkout)? else {
        return Ok(None);
    };
    let table = if let Some(specs) = &inputs.specs {
        compare(
            &inputs.repo,
            &inputs.base,
            &inputs.commit,
            specs,
            inputs.generated,
        )?
        .unwrap_or_default()
    } else {
        String::new()
    };
    if table.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    if inputs.specs.is_some() {
        cache_store(root, &cache_key(&inputs), &table)?;
    }
    Ok(Some(table))
}

pub(super) fn verify(
    db: &rusqlite::Connection,
    root: &Path,
    thread: &str,
    options: &[String],
    supplied: Option<&str>,
) -> super::Result<String> {
    if !has_install_option(options) {
        return question(supplied);
    }
    let Some(checkout) = checkout(db, thread, options)? else {
        return question(supplied);
    };
    let Some(inputs) = inputs(options, &checkout)? else {
        return question(supplied);
    };
    let expected = if inputs.specs.is_some() {
        cache_read(root, &cache_key(&inputs))?.ok_or(
            "The installation rule changes have not been prepared by the server; use workspace ask",
        )?
    } else {
        String::new()
    };
    if expected.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    if let Some(text) = supplied
        && text != expected
    {
        return Err("The supplied rule changes do not match the offered commit".into());
    }
    Ok(expected)
}

fn checkout(
    db: &rusqlite::Connection,
    thread: &str,
    options: &[String],
) -> super::Result<Option<PathBuf>> {
    if !has_install_option(options) {
        return Ok(None);
    }
    let super::types::Target::Task { id } = super::threads::target(db, thread)? else {
        return Ok(None);
    };
    let task: Value =
        crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
    let repository = super::landing::supervisor::task_repository(db, &task)?;
    let checkout = super::repositories::checkout(&repository).ok_or_else(|| {
        format!("Cannot check installation rules: repository {repository} has no host checkout")
    })?;
    Ok(Some(checkout))
}

fn cache_key(inputs: &Inputs) -> String {
    let mut digest = Sha256::new();
    digest.update(b"ac-rule-changes-v2\0");
    digest.update(include_bytes!("rule_changes.rs"));
    digest.update(inputs.base.trim().as_bytes());
    digest.update(b"\0");
    digest.update(inputs.commit.as_bytes());
    for spec in inputs.specs.iter().flatten() {
        digest.update(b"\0");
        digest.update(spec.root.as_bytes());
        digest.update(b"\0");
        digest.update(spec.executable.as_bytes());
        digest.update([u8::from(spec.receipts)]);
    }
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn cache_store(root: &Path, key: &str, table: &str) -> super::Result<()> {
    let directory = root.join("rule-changes");
    fs::create_dir_all(&directory)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = directory.join(format!(".{key}-{}-{stamp}.tmp", std::process::id()));
    let digest = digest(format!("{key}\0{table}").as_bytes());
    fs::write(&temporary, format!("{digest}\n{table}"))?;
    fs::rename(temporary, directory.join(format!("{key}.md")))?;
    Ok(())
}

fn cache_read(root: &Path, key: &str) -> super::Result<Option<String>> {
    let path = root.join("rule-changes").join(format!("{key}.md"));
    match fs::read_to_string(path) {
        Ok(text) => {
            let (digest, table) = text
                .split_once('\n')
                .ok_or("The prepared rule changes have no content digest; use workspace ask")?;
            if digest != self::digest(format!("{key}\0{table}").as_bytes()) {
                return Err(
                    "The prepared rule changes do not match their content digest; use workspace ask"
                        .into(),
                );
            }
            Ok(Some(table.to_owned()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn install_commit(options: &[String]) -> super::Result<Option<&str>> {
    let mut found = options
        .iter()
        .filter_map(|option| option.strip_prefix("Install "))
        .filter(|commit| valid_commit(commit));
    let commit = found.next();
    if found.next().is_some() {
        return Err("An installation question can name only one installed commit".into());
    }
    Ok(commit)
}

fn valid_commit(commit: &str) -> bool {
    matches!(commit.len(), 40 | 64)
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn specs(changed: &[String]) -> super::Result<Option<Vec<Spec>>> {
    let changed = changed
        .iter()
        .filter(|path| {
            path.ends_with(".lean")
                && !path.contains("/spec/generated/")
                && (path.starts_with(&format!("{SHARED_SPEC}/")) || path.contains("/spec/"))
        })
        .collect::<Vec<_>>();
    if changed.is_empty() {
        return Ok(None);
    }
    if changed
        .iter()
        .any(|path| path.starts_with(&format!("{SHARED_SPEC}/")))
    {
        return Ok(Some(SPECS.to_vec()));
    }
    let mut selected: Vec<Spec> = Vec::new();
    for path in changed {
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

fn compare(
    repo: &Path,
    base: &str,
    commit: &str,
    specs: &[Spec],
    generated: bool,
) -> super::Result<Option<String>> {
    let before = worktree(repo, base.trim())?;
    let after = worktree(repo, commit)?;
    if generated {
        for spec in specs {
            check_generated(&after.path, spec)?;
        }
    }
    let before = samples(&before.path, specs)?;
    let after = samples(&after.path, specs)?;
    render_changes(&before, &after)
}

struct Worktree {
    repo: PathBuf,
    path: PathBuf,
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

fn worktree(repo: &Path, commit: &str) -> super::Result<Worktree> {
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

fn samples(worktree: &Path, specs: &[Spec]) -> super::Result<Value> {
    let mut samples = Vec::new();
    for spec in specs {
        samples.extend(cases(worktree, spec, "cases")?);
        if spec.receipts {
            samples.extend(cases(worktree, spec, "receipt-cases")?);
        }
    }
    Ok(Value::Array(samples))
}

fn check_generated(worktree: &Path, spec: &Spec) -> super::Result<()> {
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

fn cases(worktree: &Path, spec: &Spec, command: &str) -> super::Result<Vec<Value>> {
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

fn lake() -> PathBuf {
    if Command::new("lake").arg("--version").output().is_ok() {
        return "lake".into();
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".elan/bin/lake"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| "lake".into())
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

type Rules = BTreeMap<String, BTreeMap<String, (Vec<Value>, Value)>>;

fn rule_rows(samples: &Value) -> super::Result<Rules> {
    let rules = samples.as_array().ok_or("Rule samples must be an array")?;
    let mut result: Rules = BTreeMap::new();
    for rule in rules {
        let pair = rule.as_array().ok_or("Each sampled rule must be a pair")?;
        let name = pair
            .first()
            .and_then(Value::as_str)
            .ok_or("Sampled rule has no name")?
            .to_string();
        let rows = pair
            .get(1)
            .and_then(Value::as_array)
            .ok_or("Sampled rule has no rows")?;
        let mut indexed: BTreeMap<String, (Vec<Value>, Value)> = BTreeMap::new();
        for row in rows {
            let row = row
                .as_array()
                .ok_or("A sampled rule row must be an array")?;
            let (result, args) = row.split_last().ok_or("A sampled rule row is empty")?;
            let key = serde_json::to_string(args)?;
            if let Some(previous) = indexed.get(&key) {
                if previous.1 != *result {
                    return Err(format!(
                        "Sampled rule {name} has conflicting results for one case"
                    )
                    .into());
                }
                continue;
            }
            indexed.insert(key, (args.to_vec(), result.clone()));
        }
        if let Some(previous) = result.get_mut(&name) {
            for (key, row) in indexed {
                if let Some(old) = previous.get(&key) {
                    if old.1 != row.1 {
                        return Err(format!(
                            "Sampled rule {name} has conflicting results for one case"
                        )
                        .into());
                    }
                } else {
                    previous.insert(key, row);
                }
            }
        } else {
            result.insert(name, indexed);
        }
    }
    Ok(result)
}

fn render_changes(before: &Value, after: &Value) -> super::Result<Option<String>> {
    validate_assemblies(before)?;
    validate_assemblies(after)?;
    let before = rule_rows(before)?;
    let after = rule_rows(after)?;
    let mut names = before
        .keys()
        .chain(after.keys())
        .cloned()
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    let changed_names = names
        .iter()
        .filter(|name| before.get(*name) != after.get(*name))
        .cloned()
        .collect::<Vec<_>>();
    validate_issue_templates(&after)?;
    for name in changed_names
        .iter()
        .filter(|name| name.starts_with("generated-output::"))
    {
        if !before.contains_key(name) {
            continue;
        }
        validate_output_source(&before, &after, name)?;
        let suite = name
            .strip_prefix("generated-output::")
            .and_then(|rest| rest.split("::").next())
            .unwrap_or_default();
        let specific = name
            .strip_prefix(&format!("generated-output::{suite}::"))
            .unwrap_or_default();
        let covered = if specific == "assembled" {
            changed_names.iter().any(|changed| {
                changed.starts_with(&format!("generated-output::{suite}::")) && changed != name
            })
        } else {
            changed_names.iter().any(|changed| match suite {
                "provider" => match specific {
                    "table" => {
                        changed == "provider::maximum_length"
                            || changed == "provider::category"
                            || changed == "provider::advance"
                            || changed == "provider::invalid_category"
                    }
                    "wrapper" => {
                        changed == "provider::category"
                            || changed == "provider::advance"
                            || changed == "provider::start_state"
                            || changed == "provider::accept_state"
                    }
                    "maximum_length" => changed == "provider::maximum_length",
                    "category" => changed == "provider::category",
                    "transition" => changed == "provider::advance",
                    "invalid_category" => changed == "provider::invalid_category",
                    "start_state" => changed == "provider::start_state",
                    "accept_state" => changed == "provider::accept_state",
                    "vectors" => changed == "provider::category" || changed == "provider::advance",
                    _ => false,
                },
                "compose" => match specific {
                    "tla" => false,
                    "amending" => changed == "compose::amending",
                    "header" => false,
                    _ => changed == &format!("compose-source::{specific}"),
                },
                "repository" => match specific {
                    "home" => changed == "repository::home",
                    "header" => false,
                    _ => changed == &format!("repository-source::{specific}"),
                },
                "board" => {
                    changed == &format!("board-source::{specific}")
                        || changed.starts_with(&format!("board::{specific}::"))
                }
                "delivery" => specific == "status" && changed == "delivery-manual::status",
                "workspace" => match specific {
                    "source" => changed == "workspace-manual::command_descriptions",
                    "rules" => {
                        changed.starts_with("workspace::")
                            || changed.starts_with("workspace-manual::")
                    }
                    _ => false,
                },
                "docs" => changed.starts_with("docs::") || changed.starts_with("docs-manual::"),
                "duty" => match specific {
                    "source" => changed.starts_with("duty::"),
                    "tla" => changed.starts_with("duty::"),
                    "tla_change" => changed == "duty::change",
                    "tla_outage" => changed == "duty::outage",
                    "tla_tell" => changed == "duty::tell",
                    _ => false,
                },
                "issues" => match specific {
                    "minimum" => changed == "issues::minimum_alternatives",
                    "note_encoded" | "source" | "design" | "note" => {
                        changed == "issues::minimum_alternatives"
                    }
                    _ => false,
                },
                "schedule" => match specific {
                    "source" => changed.starts_with("schedule::"),
                    "tla" => changed.starts_with("schedule::"),
                    "tla_due" => changed == "schedule::due",
                    "tla_should_start" => changed == "schedule::should_start",
                    "tla_uncertain" => changed == "schedule::uncertain",
                    "tla_next_due" => changed == "schedule::next_due",
                    _ => false,
                },
                "receipt" => {
                    changed == "compose-source::limits" || changed == "compose-source::echo"
                }
                "publication" => changed == "wiki::decide",
                "conversations" | "slots" | "journal" => false,
                _ => false,
            })
        };
        if !covered {
            return Err(format!(
                "Generated output {name} changed without a changed sampled rule for {suite}"
            )
            .into());
        }
    }
    names.retain(|name| !name.starts_with("generated-output::"));
    let mut table = String::from("| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n");
    let mut changed = 0;
    for name in names {
        let old = before.get(&name);
        let new = after.get(&name);
        let mut cases = old
            .into_iter()
            .flat_map(BTreeMap::keys)
            .chain(new.into_iter().flat_map(BTreeMap::keys))
            .cloned()
            .collect::<Vec<_>>();
        cases.sort();
        cases.dedup();
        for case in cases {
            let old = old.and_then(|rows| rows.get(&case));
            let new = new.and_then(|rows| rows.get(&case));
            if old.map(|value| &value.1) == new.map(|value| &value.1) {
                continue;
            }
            let args = new
                .or(old)
                .map(|value| value.0.as_slice())
                .unwrap_or_default();
            let before = old
                .map(|value| result_label(&name, &value.1))
                .unwrap_or_else(|| "없음".into());
            let after = new
                .map(|value| result_label(&name, &value.1))
                .unwrap_or_else(|| "없음".into());
            table.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                cell(&rule_label(&name)),
                cell(&case_label(&name, args)),
                cell(&before),
                cell(&after)
            ));
            changed += 1;
        }
    }
    if changed == 0 {
        return Ok(None);
    }
    if table.len() > 60000 {
        return Err("The changed-row table is too large for one installation decision".into());
    }
    Ok(Some(table))
}

fn validate_output_source(before: &Rules, after: &Rules, name: &str) -> super::Result<()> {
    if matches!(
        name,
        "generated-output::issues::source"
            | "generated-output::issues::design"
            | "generated-output::issues::note"
    ) {
        let old = issues_template_source(before, name);
        let new = issues_template_source(after, name);
        if old.is_some() && old != new {
            return Err(
                format!("Generated output {name} changed outside its sampled rule data").into(),
            );
        }
        return Ok(());
    }
    let Some(specific) = name.strip_prefix("generated-output::provider::") else {
        return Ok(());
    };
    let (old, new) = match specific {
        "table" => (provider_table_source(before), provider_table_source(after)),
        "wrapper" => (
            provider_wrapper_source(before),
            provider_wrapper_source(after),
        ),
        _ => return Ok(()),
    };
    if old.is_some() && old != new {
        return Err(
            format!("Generated output {name} changed outside its sampled rule data").into(),
        );
    }
    Ok(())
}

fn validate_issue_templates(after: &Rules) -> super::Result<()> {
    for name in [
        "generated-output::issues::source",
        "generated-output::issues::design",
        "generated-output::issues::note",
    ] {
        if after.contains_key(name) && issues_template_source(after, name).is_none() {
            return Err(format!(
                "Generated output {name} omits an alternative promised by its sampled rule"
            )
            .into());
        }
    }
    Ok(())
}

fn issues_template_source(rules: &Rules, name: &str) -> Option<String> {
    let source = generated_result(rules, name)?;
    if name == "generated-output::issues::source" {
        let note = generated_result(rules, "generated-output::issues::note_encoded")?;
        return Some(source.replace(note, "@NOTE_TEMPLATE@"));
    }
    let minimum = rules
        .get("generated-output::issues::minimum")?
        .values()
        .find_map(|(_, result)| result.as_u64())?;
    let mut normalized = source.replace(
        &format!("at least {minimum} other alternatives"),
        "at least @ other alternatives",
    );
    for index in 1..=minimum {
        let row = format!("| Alternative {index} | | |\n");
        if !normalized.contains(&row) {
            return None;
        }
        normalized = normalized.replace(&row, "");
    }
    Some(normalized)
}

fn provider_table_source(rules: &Rules) -> Option<String> {
    let source = generated_result(rules, "generated-output::provider::table")?;
    let maximum = generated_result(rules, "generated-output::provider::maximum_length")?;
    let category = generated_result(rules, "generated-output::provider::category")?;
    let transition = generated_result(rules, "generated-output::provider::transition")?;
    let invalid = generated_result(rules, "generated-output::provider::invalid_category")?;
    Some(
        source
            .replace(
                &format!("const MAX_LENGTH: usize = {maximum};"),
                "const MAX_LENGTH: usize = @;",
            )
            .replace(category, "@CATEGORY@")
            .replace(transition, "@TRANSITION@")
            .replace(&format!("unwrap_or({invalid})"), "unwrap_or(@)"),
    )
}

fn provider_wrapper_source(rules: &Rules) -> Option<String> {
    let source = generated_result(rules, "generated-output::provider::wrapper")?;
    let start = generated_result(rules, "generated-output::provider::start_state")?;
    let accept = generated_result(rules, "generated-output::provider::accept_state")?;
    let vectors = generated_result(rules, "generated-output::provider::vectors")?;
    Some(
        source
            .replace(
                &format!("fold({start}, step) == {accept}"),
                "fold(@, step) == @",
            )
            .replace(vectors, "@VECTORS@"),
    )
}

fn generated_result<'a>(rules: &'a Rules, name: &str) -> Option<&'a str> {
    rules
        .get(name)?
        .values()
        .find_map(|(_, result)| result.as_str())
}

fn validate_assemblies(samples: &Value) -> super::Result<()> {
    let rules = rule_rows(samples)?;
    let aggregates = rules
        .keys()
        .filter(|name| name.ends_with("::tla"))
        .cloned()
        .collect::<Vec<_>>();
    for (name, rows) in &rules {
        let Some(suite) = name
            .strip_prefix("generated-output::")
            .and_then(|rest| rest.split("::").next())
        else {
            continue;
        };
        let tla = aggregates.iter().any(|aggregate| aggregate == name);
        if !name.ends_with("::assembled") && !tla {
            continue;
        }
        let assembled = rows
            .values()
            .find_map(|(_, result)| result.as_str())
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let prefix = format!("generated-output::{suite}::");
        for (fragment_name, fragment_rows) in &rules {
            if fragment_name == name
                || !fragment_name.starts_with(&prefix)
                || fragment_name.ends_with("::shell")
                || (tla && !fragment_name.starts_with(&format!("{name}_")))
            {
                continue;
            }
            for (_, result) in fragment_rows.values() {
                if let Some(fragment) = result.as_str()
                    && !fragment.is_empty()
                    && !assembled.contains(fragment)
                {
                    return Err(format!(
                        "Generated output {assembled_name} omits its changed fragment {fragment_name}",
                        assembled_name = name
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

fn rule_label(rule: &str) -> String {
    match rule {
        "workspace::judges" => "평가자 자리".into(),
        _ => rule.into(),
    }
}

fn case_label(rule: &str, args: &[Value]) -> String {
    if rule == "workspace::judges" && args.len() == 4 && args.iter().all(|value| value.is_boolean())
    {
        return [
            if args[0].as_bool() == Some(true) {
                "지명된 소비자"
            } else {
                "지명된 소비자 아님"
            },
            if args[1].as_bool() == Some(true) {
                "작업에 지명된 소비자의 메인 재임 이력 있음"
            } else {
                "작업에 지명된 소비자의 메인 재임 이력 없음"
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
    args.iter().map(plain).collect::<Vec<_>>().join(", ")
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
    plain(result)
}

fn plain(value: &Value) -> String {
    match value {
        Value::Bool(true) => "예".into(),
        Value::Bool(false) => "아니요".into(),
        Value::Null => "없음".into(),
        _ => value.to_string(),
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rows(result: bool, extra: bool) -> Value {
        json!([[
            "workspace::judges",
            [
                [true, false, false, false, result],
                [false, true, true, extra, !result]
            ]
        ]])
    }

    #[test]
    fn only_changed_rows_become_the_korean_decision_table() {
        let table = render_changes(&rows(false, true), &rows(true, true))
            .unwrap()
            .unwrap();
        assert!(table.contains("| 평가자 자리 | 지명된 소비자 · 작업에 지명된 소비자의 메인 재임 이력 없음 · 평가자가 현재 메인 아님 · 평가자가 보고자 아님 | 평가 불가 | 평가 가능 |"));
        assert!(table.contains("| 평가자 자리 | 지명된 소비자 아님 · 작업에 지명된 소비자의 메인 재임 이력 있음 · 평가자가 현재 메인 · 평가자가 보고자 | 평가 가능 | 평가 불가 |"));
        assert_eq!(table.lines().count(), 4);
    }

    #[test]
    fn identical_rows_do_not_create_a_decision_table() {
        assert_eq!(
            render_changes(&rows(true, false), &rows(true, false)).unwrap(),
            None
        );
    }

    #[test]
    fn changed_formal_files_select_every_affected_suite() {
        let journal = specs(&["crates/ac-cli/src/journal/spec/Workspace.lean".into()]).unwrap();
        assert_eq!(journal.unwrap()[0].executable, "journalspec");
        let schedule =
            specs(&["crates/ac-cli/src/workspace/schedule/spec/Schedule.lean".into()]).unwrap();
        assert_eq!(schedule.unwrap()[0].executable, "schedulespec");
        let shared = specs(&["crates/ac-cli/spec/Translate.lean".into()]).unwrap();
        assert_eq!(shared.unwrap().len(), SPECS.len());
        assert!(
            specs(&["crates/ac-cli/src/new/spec/Unknown.lean".into()])
                .unwrap_err()
                .to_string()
                .contains("Cannot identify the rule suite")
        );
    }

    #[test]
    fn non_ascii_rule_paths_are_not_git_quoted_away() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet"]).unwrap();
        git(&repo, &["config", "user.name", "Rule check"]).unwrap();
        git(&repo, &["config", "user.email", "rule-check"]).unwrap();
        git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "Base"]).unwrap();
        let file = repo.join("crates/ac-cli/src/journal/spec/Workspace/변경.lean");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "-- changed\n").unwrap();
        git(&repo, &["add", file.to_str().unwrap()]).unwrap();
        git(&repo, &["commit", "--quiet", "-m", "Change a rule"]).unwrap();
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let inputs = inputs(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
            .unwrap()
            .unwrap();
        assert_eq!(inputs.specs.unwrap()[0].executable, "journalspec");
    }

    #[test]
    fn a_rule_file_moved_out_of_its_suite_is_still_compared() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        fs::create_dir_all(repo.join("crates/ac-cli/src/journal/spec")).unwrap();
        let old = repo.join("crates/ac-cli/src/journal/spec/Seat.lean");
        fs::write(&old, "theorem old_rule : True := by trivial\n").unwrap();
        git(&repo, &["init", "--quiet"]).unwrap();
        git(&repo, &["config", "user.name", "Rule check"]).unwrap();
        git(&repo, &["config", "user.email", "rule-check"]).unwrap();
        git(&repo, &["add", "."]).unwrap();
        git(&repo, &["commit", "--quiet", "-m", "Add a rule"]).unwrap();
        fs::create_dir(repo.join("renamed")).unwrap();
        git(
            &repo,
            &[
                "mv",
                "crates/ac-cli/src/journal/spec/Seat.lean",
                "renamed/Seat.lean",
            ],
        )
        .unwrap();
        git(&repo, &["commit", "--quiet", "-am", "Move the rule"]).unwrap();
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let found = inputs(&[format!("Install {}", head.trim())], &repo)
            .unwrap()
            .unwrap()
            .specs
            .unwrap();
        assert_eq!(found[0].executable, "journalspec");
    }

    #[test]
    fn both_git_object_id_lengths_are_installation_commits() {
        assert!(valid_commit(&"a".repeat(40)));
        assert!(valid_commit(&"b".repeat(64)));
        assert!(!valid_commit(&"a".repeat(39)));
        assert!(!valid_commit(&"a".repeat(65)));
        assert!(
            install_commit(&[
                format!("Install {}", "a".repeat(40)),
                format!("Install {}", "b".repeat(64))
            ])
            .unwrap_err()
            .to_string()
            .contains("only one installed commit")
        );
    }

    #[test]
    fn cached_evidence_is_bound_to_its_comparison_inputs() {
        let base = Inputs {
            repo: PathBuf::from("repo"),
            base: "a".repeat(40),
            commit: "b".repeat(40),
            specs: Some(vec![SPECS[0]]),
            generated: false,
        };
        let different_suite = Inputs {
            specs: Some(vec![SPECS[1]]),
            repo: base.repo.clone(),
            base: base.base.clone(),
            commit: base.commit.clone(),
            generated: false,
        };
        let different_base = Inputs {
            repo: PathBuf::from("repo"),
            base: "c".repeat(40),
            commit: "b".repeat(40),
            specs: Some(vec![SPECS[0]]),
            generated: false,
        };
        assert_ne!(cache_key(&base), cache_key(&different_suite));
        assert_ne!(cache_key(&base), cache_key(&different_base));
    }

    #[test]
    fn truncated_cached_evidence_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        cache_store(temp.path(), "key", "complete rows").unwrap();
        assert_eq!(
            cache_read(temp.path(), "key").unwrap().as_deref(),
            Some("complete rows")
        );
        fs::write(temp.path().join("rule-changes/key.md"), "digest\ntruncated").unwrap();
        assert!(
            cache_read(temp.path(), "key")
                .unwrap_err()
                .to_string()
                .contains("content digest")
        );
        cache_store(temp.path(), "other", "another complete table").unwrap();
        fs::copy(
            temp.path().join("rule-changes/other.md"),
            temp.path().join("rule-changes/key.md"),
        )
        .unwrap();
        assert!(
            cache_read(temp.path(), "key")
                .unwrap_err()
                .to_string()
                .contains("content digest")
        );
    }

    #[test]
    fn duplicate_sampled_identities_are_refused() {
        let duplicate_case = json!([[
            "workspace::judges",
            [
                [true, false, false, false, false],
                [true, false, false, false, true]
            ]
        ]]);
        assert!(
            render_changes(&duplicate_case, &duplicate_case)
                .unwrap_err()
                .to_string()
                .contains("conflicting results")
        );
        let duplicate_rule = json!([
            ["workspace::judges", [[true, false, false, false, false]]],
            ["workspace::judges", [[true, false, false, false, true]]]
        ]);
        assert!(
            render_changes(&duplicate_rule, &duplicate_rule)
                .unwrap_err()
                .to_string()
                .contains("conflicting results")
        );
    }

    #[test]
    fn a_changed_generator_without_its_rule_rows_is_refused() {
        let before = json!([
            ["generated-output::provider::category", [["old category"]]],
            ["provider::category", [[97, 0]]]
        ]);
        let generated_only = json!([
            ["generated-output::provider::category", [["wrong category"]]],
            ["provider::category", [[97, 0]]]
        ]);
        assert!(
            render_changes(&before, &generated_only)
                .unwrap_err()
                .to_string()
                .contains("changed without a changed sampled rule")
        );
        let both = json!([
            ["generated-output::provider::category", [["new category"]]],
            ["provider::category", [[97, 1]]]
        ]);
        let table = render_changes(&before, &both).unwrap().unwrap();
        assert!(table.contains("| provider::category |"), "{table}");
        assert!(!table.contains("generated-output"), "{table}");

        let board = json!([
            ["generated-output::board::settled", [["old settled"]]],
            ["board-source::shown", [[20]]]
        ]);
        let hidden_board_change = json!([
            ["generated-output::board::settled", [["wrong settled"]]],
            ["board-source::shown", [[21]]]
        ]);
        assert!(
            render_changes(&board, &hidden_board_change)
                .unwrap_err()
                .to_string()
                .contains("changed without a changed sampled rule")
        );
    }

    #[test]
    fn an_assembled_output_must_retain_every_fragment() {
        let before = json!([
            ["generated-output::compose::one", [["one"]]],
            ["generated-output::compose::two", [["two"]]],
            ["generated-output::compose::assembled", [["onetwo"]]]
        ]);
        let omitted = json!([
            ["generated-output::compose::one", [["one"]]],
            ["generated-output::compose::two", [["two"]]],
            ["generated-output::compose::assembled", [["one"]]]
        ]);
        assert!(
            render_changes(&before, &omitted)
                .unwrap_err()
                .to_string()
                .contains("omits its changed fragment generated-output::compose::two")
        );
    }

    #[test]
    fn every_generated_form_is_checked_before_sampling() {
        assert!(generated_path(".github/ISSUE_TEMPLATE/Design.md"));
        assert!(generated_path("crates/ac-cli/src/company/generated.rs"));
        assert!(generated_path(
            "crates/ac-cli/src/journal/spec/generated/ScheduleRules.tla"
        ));
        assert!(generated_path("web/src/compose.generated.ts"));
    }

    #[test]
    fn provider_source_edits_are_not_hidden_by_a_real_sample_change() {
        let before = json!([
            ["generated-output::provider::maximum_length", [["64"]]],
            ["generated-output::provider::category", [["0, 1"]]],
            ["generated-output::provider::transition", [["1, 2"]]],
            ["generated-output::provider::invalid_category", [["0"]]],
            [
                "generated-output::provider::table",
                [[
                    "const MAX_LENGTH: usize = 64; CATEGORY: [0, 1]; TRANSITION: 1, 2; unwrap_or(0)"
                ]]
            ],
            ["provider::maximum_length", [[64]]]
        ]);
        let after = json!([
            ["generated-output::provider::maximum_length", [["63"]]],
            ["generated-output::provider::category", [["0, 1"]]],
            ["generated-output::provider::transition", [["1, 2"]]],
            ["generated-output::provider::invalid_category", [["0"]]],
            [
                "generated-output::provider::table",
                [[
                    "const MAX_LENGTH: usize = 63 + 1; CATEGORY: [0, 1]; TRANSITION: 1, 2; unwrap_or(0)"
                ]]
            ],
            ["provider::maximum_length", [[63]]]
        ]);
        assert!(
            render_changes(&before, &after)
                .unwrap_err()
                .to_string()
                .contains("outside its sampled rule data")
        );
    }

    #[test]
    fn a_changed_issue_alternative_count_keeps_its_templates() {
        let before = json!([
            ["generated-output::issues::minimum", [[2]]],
            ["generated-output::issues::note_encoded", [["note 2"]]],
            [
                "generated-output::issues::source",
                [["heading\nnote 2\nfooter"]]
            ],
            [
                "generated-output::issues::design",
                [
                    [
                        "at least 2 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n"
                    ]
                ]
            ],
            [
                "generated-output::issues::note",
                [
                    [
                        "at least 2 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n"
                    ]
                ]
            ],
            ["issues::minimum_alternatives", [[2]]]
        ]);
        let after = json!([
            ["generated-output::issues::minimum", [[3]]],
            ["generated-output::issues::note_encoded", [["note 3"]]],
            [
                "generated-output::issues::source",
                [["heading\nnote 3\nfooter"]]
            ],
            [
                "generated-output::issues::design",
                [[
                    "at least 3 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n| Alternative 3 | | |\n"
                ]]
            ],
            [
                "generated-output::issues::note",
                [[
                    "at least 3 other alternatives\n| Alternative 1 | | |\n| Alternative 2 | | |\n| Alternative 3 | | |\n"
                ]]
            ],
            ["issues::minimum_alternatives", [[3]]]
        ]);
        let table = render_changes(&before, &after).unwrap().unwrap();
        assert!(
            table.contains("| issues::minimum_alternatives |"),
            "{table}"
        );
    }

    #[test]
    fn an_install_with_no_rule_change_is_checked_not_absent() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "--quiet"]).unwrap();
        git(&repo, &["config", "user.name", "Rule check"]).unwrap();
        git(&repo, &["config", "user.email", "rule-check"]).unwrap();
        git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "Base"]).unwrap();
        git(
            &repo,
            &["commit", "--quiet", "--allow-empty", "-m", "Change"],
        )
        .unwrap();
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(for_options_in(&["Hold".into()], &repo).unwrap(), None);
        assert_eq!(
            for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo).unwrap(),
            Some(None)
        );
    }

    #[test]
    fn a_real_judge_seat_change_becomes_two_korean_rows() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        git(
            Path::new("."),
            &[
                "clone",
                "--shared",
                "--quiet",
                source.to_str().unwrap(),
                repo.to_str().unwrap(),
            ],
        )
        .unwrap();
        let seat = repo.join("crates/ac-cli/src/journal/spec/Workspace/Seat.lean");
        let before = fs::read_to_string(&seat).unwrap();
        let after = before
            .replace(
                "live && (named || !reporter)",
                "live && (named || reporter)",
            )
            .replace(
                "judges false true true true = false",
                "judges false true true true = true",
            )
            .replace(
                "judges false true true false = true",
                "judges false true true false = false",
            );
        assert_ne!(before, after);
        fs::write(&seat, after).unwrap();
        git(
            &repo,
            &["add", "crates/ac-cli/src/journal/spec/Workspace/Seat.lean"],
        )
        .unwrap();
        let commit = Command::new("git")
            .args([
                "-c",
                "user.name=Rule check",
                "-c",
                "user.email=rule-check",
                "commit",
                "--quiet",
                "-m",
                "Change the judge seat",
            ])
            .current_dir(&repo)
            .status()
            .unwrap();
        assert!(commit.success());
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let table = for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
            .unwrap()
            .unwrap()
            .unwrap();
        let fixture =
            fs::read_to_string(source.join("web/tests/fixtures/judge-rule-changes.md")).unwrap();
        assert_eq!(table, fixture);
        assert_eq!(table.lines().count(), 4);
    }

    #[test]
    fn hand_generated_rule_helpers_are_compared_not_treated_as_empty() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        git(
            Path::new("."),
            &[
                "clone",
                "--shared",
                "--quiet",
                source.to_str().unwrap(),
                repo.to_str().unwrap(),
            ],
        )
        .unwrap();
        let provider = repo.join("crates/ac-cli/src/journal/spec/Provider.lean");
        let before = fs::read_to_string(&provider).unwrap();
        fs::write(
            &provider,
            before.replace("97 ≤ n && n ≤ 122", "96 ≤ n && n ≤ 122"),
        )
        .unwrap();
        assert!(
            Command::new("git")
                .args([
                    "-c",
                    "user.name=Rule check",
                    "-c",
                    "user.email=rule-check",
                    "commit",
                    "--quiet",
                    "-am",
                    "Change one provider category",
                ])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let table = for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(table.contains("| provider::category |"), "{table}");
        assert!(table.contains("96"), "{table}");

        let duty = repo.join("crates/ac-cli/src/workspace/duty/spec/Duty.lean");
        let before = fs::read_to_string(&duty).unwrap();
        fs::write(
            &duty,
            before.replace("(0x00AD, 0x00AD),", "(0x0042, 0x0042), (0x00AD, 0x00AD),"),
        )
        .unwrap();
        assert!(
            Command::new("git")
                .args([
                    "-c",
                    "user.name=Rule check",
                    "-c",
                    "user.email=rule-check",
                    "commit",
                    "--quiet",
                    "-am",
                    "Change one hidden range",
                ])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let table = for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(table.contains("| duty::hidden_ranges |"), "{table}");
        assert!(table.contains("66"), "{table}");

        let docs = repo.join("crates/ac-cli/src/docs/spec/Rules.lean");
        let before = fs::read_to_string(&docs).unwrap();
        fs::write(
            &docs,
            before.replace(
                "def fileBytes : Nat := 102400",
                "def fileBytes : Nat := 102401",
            ),
        )
        .unwrap();
        assert!(
            Command::new("git")
                .args([
                    "-c",
                    "user.name=Rule check",
                    "-c",
                    "user.email=rule-check",
                    "commit",
                    "--quiet",
                    "-am",
                    "Change the document size limit",
                ])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let table = for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(table.contains("| docs-manual::profile_rule |"), "{table}");
        assert!(table.contains("102401"), "{table}");

        let issues = repo.join("crates/ac-cli/src/issues/spec/Emit.lean");
        let before = fs::read_to_string(&issues).unwrap();
        fs::write(
            &issues,
            before.replace(
                "[\"Option\", \"Capability and tradeoffs\", \"Evidence\"]",
                "[\"Choice\", \"Capability and tradeoffs\", \"Evidence\"]",
            ),
        )
        .unwrap();
        assert!(
            Command::new("git")
                .args([
                    "-c",
                    "user.name=Rule check",
                    "-c",
                    "user.email=rule-check",
                    "commit",
                    "--quiet",
                    "-am",
                    "Change the comparison heading",
                ])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let head = git(&repo, &["rev-parse", "HEAD"]).unwrap();
        let error = for_options_in(&[format!("Install {}", head.trim()), "Hold".into()], &repo)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("changed without a changed sampled rule"),
            "{error}"
        );
    }
}
