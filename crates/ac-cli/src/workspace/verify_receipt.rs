use super::verify_environment::{self, EnvironmentFields, Pins, Scope};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Receipt {
    pub tree: String,
    pub millis: u64,
    pub fingerprint: String,
    pub scope: String,
}

#[derive(Debug, Clone)]
pub(crate) struct Admission {
    pub tree: Option<String>,
    pub receipt: Option<Receipt>,
    pub reason: Option<String>,
}

impl Admission {
    fn rejected(tree: Option<String>, reason: String) -> Self {
        Self {
            tree,
            receipt: None,
            reason: Some(reason),
        }
    }

    fn accepted(tree: String, receipt: Receipt) -> Self {
        Self {
            tree: Some(tree),
            receipt: Some(receipt),
            reason: None,
        }
    }
}

fn git_output(checkout: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .current_dir(checkout)
        .args(args)
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && !text.is_empty()).then_some(text)
}

pub(crate) fn is_oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl Receipt {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if !is_oid(&self.tree) {
            return Err(format!(
                "verification receipt tree {} is not a Git tree object ID",
                self.tree
            ));
        }
        if self.millis == 0 || self.millis > i64::MAX as u64 {
            return Err("verification receipt elapsed milliseconds must be positive".into());
        }
        if self.fingerprint.len() != 64
            || !self
                .fingerprint
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("verification receipt environment digest is not a 64-hex SHA-256".into());
        }
        Ok(())
    }

    pub(crate) fn matches(&self, tree: &str) -> Result<(), String> {
        self.validate()?;
        if self.tree != tree {
            return Err(format!(
                "verification receipt tree {} does not match report tree {}",
                short(&self.tree),
                short(tree)
            ));
        }
        Ok(())
    }

    pub(crate) fn matches_environment(&self, scope: Scope, fields: &EnvironmentFields) -> bool {
        self.fingerprint == fields.scope_digest(scope)
    }
}

pub(crate) fn short(value: &str) -> &str {
    value.get(..12).unwrap_or(value)
}

pub(crate) fn tree_for(checkout: &Path, commit: &str) -> Result<String, String> {
    if !is_oid(commit) {
        return Err("report commit is not a full lowercase Git object ID".into());
    }
    let tree = git_output(
        checkout,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{commit}^{{tree}}"),
        ],
    )
    .ok_or_else(|| format!("report commit {} tree is unavailable", short(commit)))?;
    if !is_oid(&tree) {
        return Err("report commit resolved to an invalid tree object ID".into());
    }
    Ok(tree)
}

pub(crate) enum Marker {
    Absent,
    Found(Receipt),
    Invalid(String),
}

fn common_dir(checkout: &Path) -> Result<PathBuf, String> {
    git_output(
        checkout,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .map(PathBuf::from)
    .ok_or_else(|| "shared Git directory is unavailable".into())
}

pub(crate) fn marker(checkout: &Path, tree: &str, digest: &str) -> Marker {
    if !is_oid(tree) {
        return Marker::Invalid("report tree is not a Git tree object ID".into());
    }
    let common = match common_dir(checkout) {
        Ok(common) => common,
        Err(error) => return Marker::Invalid(error),
    };
    let path = common
        .join("ac-verify")
        .join("receipts")
        .join(format!("{tree}-{digest}"));
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Marker::Absent,
        Err(error) => return Marker::Invalid(format!("verification marker unreadable: {error}")),
    };
    parse(&text)
}

fn parse(text: &str) -> Marker {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != 3 {
        return Marker::Invalid(
            "verification receipt must have three lines: tree, environment digest, millis".into(),
        );
    }
    let Ok(millis) = lines[2].trim().parse::<u64>() else {
        return Marker::Invalid("verification receipt elapsed milliseconds are invalid".into());
    };
    let receipt = Receipt {
        tree: lines[0].trim().to_owned(),
        millis,
        fingerprint: lines[1].trim().to_owned(),
        scope: String::new(),
    };
    if let Err(error) = receipt.validate() {
        return Marker::Invalid(error);
    }
    Marker::Found(receipt)
}

fn carried(checkout: &Path, tree: &str, digest: &str) -> Marker {
    if !is_oid(tree) {
        return Marker::Invalid("report tree is not a Git tree object ID".into());
    }
    static ASKED: std::sync::Mutex<Vec<(String, std::time::Instant)>> =
        std::sync::Mutex::new(Vec::new());
    let key = format!("{}:{tree}-{digest}", checkout.display());
    if !cfg!(test)
        && let Ok(mut asked) = ASKED.lock()
    {
        asked.retain(|(_, at)| at.elapsed() < Duration::from_secs(30));
        if asked.iter().any(|(known, _)| *known == key) {
            return Marker::Absent;
        }
    }
    let local = format!("refs/ac-verify-carried/{tree}-{digest}");
    let mut fetch = Command::new("git");
    fetch
        .current_dir(checkout)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "fetch",
            "--no-tags",
            "--quiet",
            "origin",
            &format!("+refs/ac-verify/{tree}-{digest}:{local}"),
        ]);
    if super::landing::bounded_for(fetch, &[], Duration::from_secs(5)).is_err() {
        if !cfg!(test)
            && let Ok(mut asked) = ASKED.lock()
        {
            asked.push((key, std::time::Instant::now()));
        }
        return Marker::Absent;
    }
    if git_output(checkout, &["cat-file", "-t", &local]).as_deref() != Some("blob") {
        return Marker::Invalid("carried verification receipt is not a blob".into());
    }
    if git_output(checkout, &["cat-file", "-s", &local])
        .and_then(|size| size.parse::<u64>().ok())
        .is_none_or(|size| size > 512)
    {
        return Marker::Invalid("carried verification receipt has an unexpected size".into());
    }
    match git_output(checkout, &["cat-file", "blob", &local]) {
        Some(text) => parse(&text),
        None => Marker::Invalid("carried verification receipt is unreadable".into()),
    }
}

pub(crate) fn pins_for_tree(checkout: &Path, tree: &str, scope: Scope) -> Result<Pins, String> {
    let file = |path: &str| {
        git_output(checkout, &["show", &format!("{tree}:{path}")]).ok_or_else(|| {
            format!("report tree is missing {path} to establish the expected environment")
        })
    };
    let optional = |path: &str| git_output(checkout, &["show", &format!("{tree}:{path}")]);
    let lean = if scope == Scope::Full {
        Some(file("lean-toolchain")?)
    } else {
        optional("lean-toolchain")
    };
    let package = if scope == Scope::Full {
        Some(file("web/package.json")?)
    } else {
        optional("web/package.json")
    };
    verify_environment::parse_pins(
        &file("rust-toolchain.toml")?,
        lean.as_deref(),
        &file(".node-version")?,
        package.as_deref(),
        &file("tools/xtask/pins.rs")?,
    )
}

pub(crate) fn admission(
    checkout: &Path,
    commit: Option<&str>,
    expected_environment: Option<&str>,
) -> Admission {
    let Some(commit) = commit else {
        return Admission::rejected(None, "report has no commit".into());
    };
    let expected = match expected_environment {
        Some(text) => match EnvironmentFields::parse(text) {
            Ok(fields) => fields,
            Err(error) => {
                return Admission::rejected(
                    None,
                    format!("report's expected verification environment is invalid: {error}"),
                );
            }
        },
        None => {
            return Admission::rejected(
                None,
                "report has no expected verification environment; report again with the current ac CLI or include gate.environment".into(),
            );
        }
    };
    let tree = match tree_for(checkout, commit) {
        Ok(tree) => tree,
        Err(error) => return Admission::rejected(None, error),
    };
    let platform = if expected.os == "macos" {
        Scope::Macos
    } else {
        Scope::Full
    };
    let mut errors = Vec::new();
    for lookup in [marker, carried] {
        for scope in [platform, Scope::Docs] {
            let digest = expected.scope_digest(scope);
            let mut receipt = match lookup(checkout, &tree, &digest) {
                Marker::Absent => continue,
                Marker::Invalid(error) => {
                    errors.push(error);
                    continue;
                }
                Marker::Found(receipt) => receipt,
            };
            let valid = receipt.matches(&tree).and_then(|()| {
                if !receipt.matches_environment(scope, &expected) {
                    return Err(
                        "verification receipt does not match the report's expected environment"
                            .into(),
                    );
                }
                expected.validate_pins(scope, &pins_for_tree(checkout, &tree, scope)?)
            });
            if let Err(error) = valid {
                errors.push(error);
                continue;
            }
            receipt.scope = scope.token().to_owned();
            return Admission::accepted(tree, receipt);
        }
    }
    let prefix = format!("{tree}-");
    let other = common_dir(checkout)
        .ok()
        .and_then(|dir| fs::read_dir(dir.join("ac-verify/receipts")).ok())
        .is_some_and(|mut entries| {
            entries.any(|entry| {
                entry.is_ok_and(|e| e.file_name().to_string_lossy().starts_with(&prefix))
            })
        });
    if errors.is_empty() && other {
        errors.push("no receipt matches the report's expected environment".into());
    }
    let reason = if errors.is_empty() {
        format!("no verification marker for tree {}", short(&tree))
    } else {
        errors.join(", ")
    };
    Admission::rejected(
        Some(tree.clone()),
        format!(
            "{reason}. Run `cargo xtask verify` and push the printed refs/ac-verify/{tree}-<scoped-digest> to origin"
        ),
    )
}

pub(crate) fn public_blob(name: &str, bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let Marker::Found(receipt) = parse(text) else {
        return false;
    };
    let Receipt {
        tree,
        fingerprint,
        millis,
        ..
    } = receipt;
    name == format!("refs/ac-verify/{tree}-{fingerprint}")
        && text == format!("{tree}\n{fingerprint}\n{millis}\n")
}

#[cfg(test)]
#[path = "verify_receipt_tests.rs"]
mod tests;
