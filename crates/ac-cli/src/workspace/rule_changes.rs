use serde_json::{Value, json, value::RawValue};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Command,
};

mod table;
#[cfg(test)]
mod tests;
mod words;

type Result<T> = std::result::Result<T, String>;
type Samples = BTreeMap<String, Box<RawValue>>;

const LONG_VALUE: usize = 80;
const SHARED: &str = "crates/ac-cli/spec";

pub(super) fn evidence(repo: &Path, base: &str, commit: &str) -> super::Result<Value> {
    let (head, _) = super::landing::serial::integrate(repo, base, commit)?
        .ok_or("Cannot compare conflicting integration")?;
    let repo = PathBuf::from(git(repo, &["rev-parse", "--show-toplevel"])?.trim());
    let changed = git(
        &repo,
        &["diff", "--no-renames", "--name-only", "-z", base, &head],
    )?;
    let changed = changed
        .split('\0')
        .filter(|path| !path.is_empty())
        .collect::<Vec<_>>();
    let generated = generated(&changed);
    let specs = &specs(&repo, base)? | &specs(&repo, &head)?;
    let suites = suites(&changed, &specs)?;
    let (before, after) = if suites.is_empty() {
        Default::default()
    } else {
        let temp = tempfile::tempdir()?;
        let trees = [(base, "before"), (&head, "after")]
            .map(|(commit, name)| Tree::new(&repo, commit, temp.path().join(name)));
        let [before, after] = trees;
        let (before, after) = (before?, after?);
        std::thread::scope(|scope| {
            let before = scope.spawn(|| before.samples(&suites, false));
            let after = after.samples(&suites, true)?;
            let before = before.join().map_err(|_| "The base samples stopped")??;
            Ok::<_, String>((before, after))
        })?
    };
    let code = generated.iter().filter(|path| !path.ends_with(".md"));
    let diff = ["diff", "-U0", "--no-renames", base, &head, "--"];
    let diff = diff.into_iter().chain(code.copied()).collect::<Vec<_>>();
    let constants = match diff.last() {
        Some(&"--") => Vec::new(),
        _ => constants(&git(&repo, &diff)?),
    };
    let table = table::changed(&before, &after, &generated, &constants)?;
    let commit = git(&repo, &["rev-parse", &format!("{commit}^{{commit}}")])?;
    let commit = commit.trim();
    Ok(json!({
        "reference": format!("ac:rule-changes:{base}:{head}:{commit}"),
        "observation": table,
    }))
}

fn generated<'a>(changed: &[&'a str]) -> Vec<&'a str> {
    let written = |path: &&str| {
        [".github/ISSUE_TEMPLATE/Design.md", "docs/Concept Map.md"].contains(path)
            || path.contains("/generated/")
            || path.ends_with("generated.rs")
            || path.ends_with("generated.ts")
    };
    changed.iter().copied().filter(written).collect()
}

fn constants(diff: &str) -> Vec<String> {
    let mut found = BTreeMap::<String, (&str, [Vec<&str>; 2])>::new();
    for line in diff.lines() {
        let (side, text) = match line.split_at_checked(1) {
            Some(("-", text)) => (0, text),
            Some(("+", text)) => (1, text),
            _ => continue,
        };
        let text = ["export ", "pub(crate) ", "pub ", "const "]
            .iter()
            .fold(text.trim(), |text, word| {
                text.strip_prefix(word).unwrap_or(text)
            });
        let Some((name, value)) = text.split_once(" == ").or_else(|| text.split_once(" = ")) else {
            continue;
        };
        let name = name.split(':').next().unwrap_or_default().trim();
        let value = value.trim_end_matches(';');
        let named = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let quoted = value.len() > 1 && value.starts_with('"') && value.ends_with('"');
        let scalar = quoted || value.parse::<f64>().is_ok() || value.parse::<bool>().is_ok();
        if named && scalar {
            let key = name.replace('_', "").to_lowercase();
            let values = &mut found.entry(key).or_insert((name, Default::default())).1[side];
            if !values.contains(&value) {
                values.push(value);
            }
        }
    }
    found
        .into_values()
        .filter_map(
            |(name, [was, now])| match (was.as_slice(), now.as_slice()) {
                ([was], [now]) if was != now && was.len().max(now.len()) > LONG_VALUE => {
                    Some(format!("{name}(긴 값 생략)"))
                }
                ([was], [now]) if was != now => Some(format!("{name} {was} → {now}")),
                _ => None,
            },
        )
        .collect()
}

fn specs(repo: &Path, commit: &str) -> Result<BTreeSet<String>> {
    let files = git(repo, &["ls-tree", "-rz", "--name-only", commit, "crates"])?;
    let specs = files.split('\0');
    let specs = specs.filter_map(|path| path.strip_suffix("/lakefile.toml"));
    Ok(specs.map(str::to_owned).collect())
}

fn suite(root: &str) -> String {
    let domain = root.trim_end_matches("/spec").rsplit('/').next();
    format!("{}spec", domain.unwrap_or_default().trim_end_matches('s'))
}

fn suites<'a>(changed: &[&str], specs: &'a BTreeSet<String>) -> Result<Vec<&'a str>> {
    let specs = || {
        specs
            .iter()
            .map(String::as_str)
            .filter(|root| *root != SHARED)
    };
    let within = |path: &str, root: &str| {
        path.strip_prefix(root)
            .is_some_and(|rest| rest.starts_with('/') && !rest.starts_with("/generated/"))
    };
    if changed
        .iter()
        .any(|path| *path == "lean-toolchain" || within(path, SHARED))
    {
        return Ok(specs().collect());
    }
    let known = |path: &str| specs().any(|root| within(path, root));
    if let Some(path) = changed
        .iter()
        .find(|path| path.ends_with(".lean") && !known(path))
    {
        return Err(format!(
            "Cannot identify the rule suite for changed Lean file {path}"
        ));
    }
    Ok(specs()
        .filter(|root| changed.iter().any(|path| within(path, root)))
        .collect())
}

struct Tree<'a> {
    repo: &'a Path,
    path: PathBuf,
}

impl Drop for Tree<'_> {
    fn drop(&mut self) {
        let path = self.path.to_string_lossy();
        let _ = git(self.repo, &["worktree", "remove", "--force", &path]);
    }
}

impl<'a> Tree<'a> {
    fn new(repo: &'a Path, commit: &str, path: PathBuf) -> Result<Self> {
        let name = path.to_str().ok_or("Temporary rule path is not UTF-8")?;
        git(
            repo,
            &["worktree", "add", "--detach", "--quiet", name, commit],
        )?;
        Ok(Self { repo, path })
    }

    fn samples(&self, suites: &[&str], check: bool) -> Result<Samples> {
        let mut samples = Samples::new();
        for root in suites.iter().copied().chain([SHARED]) {
            self.reuse_build(root)?;
        }
        for root in suites.iter().filter(|root| self.path.join(root).is_dir()) {
            let suite = &suite(root);
            if check {
                self.lake(root, suite, "check-generated")?;
            }
            for command in ["cases", "receipt-cases"] {
                if command == "receipt-cases" && suite != "journalspec" {
                    continue;
                }
                let output = self.lake(root, suite, command)?;
                let rules: Vec<(String, Box<RawValue>)> = serde_json::from_slice(&output)
                    .map_err(|error| format!("{suite} {command} is not a rule list: {error}"))?;
                for (name, rows) in rules {
                    if samples.insert(name.clone(), rows).is_some() {
                        return Err(format!("Rule {name} is sampled twice"));
                    }
                }
            }
        }
        Ok(samples)
    }

    fn reuse_build(&self, root: &str) -> Result<()> {
        let built = self.repo.join(root).join(".lake");
        let target = self.path.join(root);
        if built.is_dir() && target.is_dir() {
            let mut copy = Command::new("cp");
            copy.arg("-Rp")
                .args([built.join("."), target.join(".lake")]);
            output(copy, &format!("Copying the Lean build of {root}"))?;
        }
        Ok(())
    }

    fn lake(&self, root: &str, suite: &str, command: &str) -> Result<Vec<u8>> {
        let elan = std::env::var_os("HOME").map(|home| Path::new(&home).join(".elan/bin/lake"));
        let program = elan
            .filter(|path| path.is_file())
            .unwrap_or_else(|| "lake".into());
        let mut lake = Command::new(program);
        lake.args(["-d", root, "exe", suite, command])
            .current_dir(&self.path);
        output(lake, &format!("{suite} {command}"))
    }
}

fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    let mut git = Command::new("git");
    git.args(args).current_dir(cwd);
    String::from_utf8(output(git, &format!("git {}", args[0]))?).map_err(|error| error.to_string())
}

fn output(mut command: Command, name: &str) -> Result<Vec<u8>> {
    let output = command
        .output()
        .map_err(|error| format!("{name} did not start: {error}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let error = String::from_utf8_lossy(&output.stderr);
    let lines = error.lines().collect::<Vec<_>>();
    let tail = lines[lines.len().saturating_sub(12)..].join("\n");
    Err(format!("{name} failed: {tail}"))
}
