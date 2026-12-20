use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

mod alias_binding;
mod audit;
mod consumers;
mod generated_binding;
mod output_binding;
mod preparation;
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
        &inputs.consumers,
    )?))
}

struct Inputs {
    repo: PathBuf,
    base: String,
    commit: String,
    specs: Option<Vec<Spec>>,
    consumers: Vec<presence::Consumer>,
    generated: bool,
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
    let generated = changed.iter().any(|path| generated_path(path));
    let consumers = consumers::changed(&repo, base.trim(), commit, &changed)?;
    let mut selected = specs(&changed)?;
    if !consumers.is_empty() && !generated {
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
        consumers,
        generated,
    }))
}

pub(super) fn generated_path(path: &str) -> bool {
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
            &inputs.consumers,
        )?
        .unwrap_or_default()
    } else {
        String::new()
    };
    if table.len() > 65536 {
        return Err("Question rule changes must contain at most 65536 bytes".into());
    }
    let cache = inputs.specs.as_ref().map(|_| cache_key(&inputs));
    if let Some(cache) = &cache {
        cache_store(root, cache, &table)?;
    }
    let implementation = implementation_digest();
    preparation::store(
        root,
        &preparation::key(thread, options, &checkout, &implementation),
        &implementation,
        cache.as_deref(),
    )?;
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
    let implementation = implementation_digest();
    let key = preparation::key(thread, options, &checkout, &implementation);
    let expected = match preparation::read(root, &key, &implementation)?.ok_or(
        "The installation rule changes have not been prepared by the server; use workspace ask",
    )? {
        Some(cache) => cache_read(root, &cache)?.ok_or(
            "The installation rule changes have not been prepared by the server; use workspace ask",
        )?,
        None => String::new(),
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
    digest.update(b"ac-rule-changes-v3\0");
    digest.update(implementation_digest().as_bytes());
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

fn implementation_digest() -> String {
    let mut digest = Sha256::new();
    digest.update(b"ac-rule-implementation-v1\0");
    digest.update(include_bytes!("rule_changes.rs"));
    digest.update(include_bytes!("rule_changes/audit.rs"));
    digest.update(include_bytes!("rule_changes/alias_binding.rs"));
    digest.update(include_bytes!("rule_changes/consumers.rs"));
    digest.update(include_bytes!("rule_changes/generated_binding.rs"));
    digest.update(include_bytes!("rule_changes/preparation.rs"));
    digest.update(include_bytes!("rule_changes/presence.rs"));
    digest.update(include_bytes!("rule_changes/reexports.rs"));
    digest.update(include_bytes!("rule_changes/sampling.rs"));
    digest.update(include_bytes!("rule_changes/scalar_binding.rs"));
    digest.update(include_bytes!("rule_changes/test_sources.rs"));
    digest.update(include_bytes!("rule_changes/render.rs"));
    digest.update(include_bytes!("rule_changes/rust_outputs.rs"));
    digest.update(include_bytes!("rule_changes/output_binding.rs"));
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
    generated: bool,
    consumers: &[presence::Consumer],
) -> super::Result<Option<String>> {
    let before = worktree(repo, base.trim())?;
    let after = worktree(repo, commit)?;
    if generated {
        for spec in specs {
            check_generated(&after.path, spec)?;
        }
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
