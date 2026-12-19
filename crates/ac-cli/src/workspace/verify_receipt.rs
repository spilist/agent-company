use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Receipt {
    pub tree: String,
    pub fingerprint: String,
    pub millis: u64,
}

#[derive(Debug)]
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
        if self.fingerprint.len() != 64 || !is_oid(&self.fingerprint) {
            return Err(
                "verification receipt environment fingerprint is not a 64-hex SHA-256".into(),
            );
        }
        if self.millis == 0 || self.millis > i64::MAX as u64 {
            return Err("verification receipt elapsed milliseconds must be positive".into());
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
    let path = common.join("ac-verify").join("reuse").join(&tree[..2]);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Marker::Absent,
        Err(error) => return Marker::Invalid(format!("verification marker unreadable: {error}")),
    };
    let mut lines = text.lines();
    let (Some(tree_line), Some(fingerprint), Some(millis)) =
        (lines.next(), lines.next(), lines.next())
    else {
        return Marker::Invalid("verification marker is incomplete".into());
    };
    if lines.next().is_some() {
        return Marker::Invalid("verification marker has extra lines".into());
    }
    let Ok(millis) = millis.trim().parse::<u64>() else {
        return Marker::Invalid("verification marker elapsed milliseconds are invalid".into());
    };
    let receipt = Receipt {
        tree: tree_line.trim().to_owned(),
        fingerprint: fingerprint.trim().to_owned(),
        millis,
    };
    if let Err(error) = receipt.validate() {
        return Marker::Invalid(error);
    }
    Marker::Found(receipt)
}

pub(crate) fn admission(checkout: &Path, commit: Option<&str>) -> Admission {
    let Some(commit) = commit else {
        return Admission::rejected(None, "report has no commit".into());
    };
    let tree = match tree_for(checkout, commit) {
        Ok(tree) => tree,
        Err(error) => return Admission::rejected(None, error),
    };
    match marker(checkout, &tree) {
        Marker::Found(receipt) => match receipt.matches(&tree) {
            Ok(()) => Admission::accepted(tree, receipt),
            Err(error) => Admission::rejected(Some(tree), error),
        },
        Marker::Absent => Admission::rejected(
            Some(tree.clone()),
            format!("no verification marker for tree {}", short(&tree)),
        ),
        Marker::Invalid(error) => Admission::rejected(Some(tree), error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(repo: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(repo)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn fixture() -> (tempfile::TempDir, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git(repo, &["init", "-qb", "main"]);
        git(repo, &["config", "user.name", "Worker"]);
        git(
            repo,
            &["config", "user.email", concat!("worker@", "example.test")],
        );
        fs::write(repo.join("file"), "base").unwrap();
        git(repo, &["add", "file"]);
        git(repo, &["commit", "-qm", "base"]);
        let commit = git(repo, &["rev-parse", "HEAD"]);
        let tree = git(repo, &["rev-parse", "HEAD^{tree}"]);
        (dir, commit, tree)
    }

    fn write_marker(repo: &Path, path_tree: &str, tree: &str, fingerprint: &str, millis: u64) {
        let dir = repo.join(".git/ac-verify/reuse");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(&path_tree[..2]),
            format!("{tree}\n{fingerprint}\n{millis}\n"),
        )
        .unwrap();
    }

    fn receipt(tree: &str, fingerprint: &str, millis: u64) -> Receipt {
        Receipt {
            tree: tree.into(),
            fingerprint: fingerprint.into(),
            millis,
        }
    }

    #[test]
    fn marker_must_match_tree_and_carry_a_valid_environment_key() {
        let (dir, commit, tree) = fixture();
        let other = "b".repeat(40);
        let fingerprint = "a".repeat(64);
        let repo = dir.path();
        assert_eq!(tree_for(repo, &commit).unwrap(), tree);
        assert!(matches!(marker(repo, &tree), Marker::Absent));
        write_marker(repo, &tree, &tree, &fingerprint, 123);
        let Marker::Found(found) = marker(repo, &tree) else {
            panic!("marker should be found");
        };
        assert_eq!(found, receipt(&tree, &fingerprint, 123));
        assert!(found.matches(&tree).is_ok());
        assert!(found.matches(&other).is_err());
        assert!(receipt(&tree, "xyz", 123).validate().is_err());
        assert!(receipt(&tree, &fingerprint, 0).validate().is_err());
        assert!(receipt("short", &fingerprint, 123).validate().is_err());
        let accepted = admission(repo, Some(&commit));
        assert!(accepted.receipt.is_some() && accepted.reason.is_none());
        write_marker(repo, &tree, &other, &fingerprint, 123);
        let wrong = admission(repo, Some(&commit));
        assert!(wrong.receipt.is_none());
        assert!(wrong.reason.unwrap().contains("does not match report tree"));
        write_marker(repo, &tree, &tree, &fingerprint, 0);
        assert!(matches!(marker(repo, &tree), Marker::Invalid(_)));
        fs::remove_file(repo.join(".git/ac-verify/reuse").join(&tree[..2])).unwrap();
        let absent = admission(repo, Some(&commit));
        assert!(
            absent
                .reason
                .unwrap()
                .contains("no verification marker for tree")
        );
    }
}
