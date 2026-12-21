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
    pub scope: String,
    pub environment: String,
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
        Scope::parse(&self.scope)?;
        let fields = EnvironmentFields::parse(&self.environment)?;
        if fields.canonical() != self.environment {
            return Err("verification receipt environment descriptor is not canonical".into());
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

    pub(crate) fn fields(&self) -> Result<(Scope, EnvironmentFields), String> {
        let scope = Scope::parse(&self.scope)?;
        let fields = EnvironmentFields::parse(&self.environment)?;
        Ok((scope, fields))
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

pub(crate) fn marker(checkout: &Path, tree: &str) -> Marker {
    if !is_oid(tree) {
        return Marker::Invalid("report tree is not a Git tree object ID".into());
    }
    let common = match common_dir(checkout) {
        Ok(common) => common,
        Err(error) => return Marker::Invalid(error),
    };
    let path = common.join("ac-verify").join("receipts").join(tree);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Marker::Absent,
        Err(error) => return Marker::Invalid(format!("verification marker unreadable: {error}")),
    };
    parse(&text)
}

fn parse(text: &str) -> Marker {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() == 3 {
        return Marker::Invalid(
            "verification receipt uses the old 3-line fingerprint format; rerun `cargo xtask verify` to write the environment descriptor".into(),
        );
    }
    if lines.len() != 4 {
        return Marker::Invalid(
            "verification receipt must have four lines: tree, millis, scope, environment".into(),
        );
    }
    let Ok(millis) = lines[1].trim().parse::<u64>() else {
        return Marker::Invalid("verification receipt elapsed milliseconds are invalid".into());
    };
    let receipt = Receipt {
        tree: lines[0].trim().to_owned(),
        millis,
        scope: lines[2].trim().to_owned(),
        environment: lines[3].trim().to_owned(),
    };
    if let Err(error) = receipt.validate() {
        return Marker::Invalid(error);
    }
    Marker::Found(receipt)
}

fn carried(checkout: &Path, tree: &str) -> Marker {
    if !is_oid(tree) {
        return Marker::Invalid("report tree is not a Git tree object ID".into());
    }
    static ASKED: std::sync::Mutex<Vec<(String, std::time::Instant)>> =
        std::sync::Mutex::new(Vec::new());
    let key = format!("{}:{tree}", checkout.display());
    if !cfg!(test)
        && let Ok(mut asked) = ASKED.lock()
    {
        asked.retain(|(_, at)| at.elapsed() < Duration::from_secs(30));
        if asked.iter().any(|(known, _)| *known == key) {
            return Marker::Absent;
        }
    }
    let local = format!("refs/ac-verify-carried/{tree}");
    let mut fetch = Command::new("git");
    fetch
        .current_dir(checkout)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "fetch",
            "--no-tags",
            "--quiet",
            "origin",
            &format!("+refs/ac-verify/{tree}:{local}"),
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
    let found = match marker(checkout, &tree) {
        Marker::Absent => carried(checkout, &tree),
        other => other,
    };
    match found {
        Marker::Found(receipt) => match receipt.matches(&tree) {
            Ok(()) => {
                let (scope, fields) = match receipt.fields() {
                    Ok(parsed) => parsed,
                    Err(error) => return Admission::rejected(Some(tree), error),
                };
                if !fields.same_for(&expected, scope) {
                    return Admission::rejected(
                        Some(tree),
                        "verification receipt environment does not match the report's expected environment; rerun `cargo xtask verify` in the current environment and submit a new report".into(),
                    );
                }
                let pins = match pins_for_tree(checkout, &tree, scope) {
                    Ok(pins) => pins,
                    Err(error) => return Admission::rejected(Some(tree), error),
                };
                if let Err(error) = fields.validate_pins(scope, &pins) {
                    return Admission::rejected(Some(tree), error);
                }
                Admission::accepted(tree, receipt)
            }
            Err(error) => Admission::rejected(Some(tree), error),
        },
        Marker::Absent => Admission::rejected(
            Some(tree.clone()),
            format!(
                "no verification marker for tree {} here or at origin refs/ac-verify/{tree}; verify that commit with `cargo xtask verify` in any clone, push `refs/ac-verify/{tree}` to origin and the queue reads it on its next pass",
                short(&tree)
            ),
        ),
        Marker::Invalid(error) => Admission::rejected(Some(tree), error),
    }
}

#[cfg(test)]
#[path = "verify_receipt_tests.rs"]
mod tests;
