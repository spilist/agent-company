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
    pub fingerprint: String,
    pub millis: u64,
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
    let path = common.join("ac-verify").join("receipts").join(tree);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Marker::Absent,
        Err(error) => return Marker::Invalid(format!("verification marker unreadable: {error}")),
    };
    parse(&text)
}

fn parse(text: &str) -> Marker {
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

pub(crate) fn admission(checkout: &Path, commit: Option<&str>) -> Admission {
    let Some(commit) = commit else {
        return Admission::rejected(None, "report has no commit".into());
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
            Ok(()) => Admission::accepted(tree, receipt),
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
        let dir = repo.join(".git/ac-verify/receipts");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(path_tree),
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
        fs::remove_file(repo.join(".git/ac-verify/receipts").join(&tree)).unwrap();
        let absent = admission(repo, Some(&commit));
        assert!(
            absent
                .reason
                .unwrap()
                .contains("no verification marker for tree")
        );
    }

    fn publish(worker: &Path, tree: &str, text: &str) {
        let blob = Command::new("git")
            .current_dir(worker)
            .args(["hash-object", "-w", "--stdin"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child.stdin.take().unwrap().write_all(text.as_bytes())?;
                child.wait_with_output()
            })
            .unwrap();
        let blob = String::from_utf8(blob.stdout).unwrap().trim().to_owned();
        let name = format!("refs/ac-verify/{tree}");
        git(worker, &["update-ref", &name, &blob]);
        git(
            worker,
            &["push", "-q", "-f", "origin", &format!("{name}:{name}")],
        );
    }

    #[test]
    fn a_receipt_pushed_from_another_clone_admits_only_its_own_tree() {
        let (hq, commit, tree) = fixture();
        let origin = tempfile::tempdir().unwrap();
        let bare = origin.path().join("origin.git");
        git(
            hq.path(),
            &["clone", "-q", "--bare", ".", bare.to_str().unwrap()],
        );
        git(
            hq.path(),
            &["remote", "add", "origin", bare.to_str().unwrap()],
        );
        let work = tempfile::tempdir().unwrap();
        let worker = work.path().join("worker");
        git(
            work.path(),
            &[
                "clone",
                "-q",
                bare.to_str().unwrap(),
                worker.to_str().unwrap(),
            ],
        );
        let fingerprint = "a".repeat(64);
        let absent = admission(hq.path(), Some(&commit));
        assert!(absent.receipt.is_none());
        assert!(
            absent
                .reason
                .unwrap()
                .contains(&format!("refs/ac-verify/{tree}"))
        );
        let other = "b".repeat(40);
        publish(&worker, &tree, &format!("{other}\n{fingerprint}\n9\n"));
        let forged = admission(hq.path(), Some(&commit));
        assert!(forged.receipt.is_none());
        assert!(
            forged
                .reason
                .unwrap()
                .contains("does not match report tree")
        );
        publish(&worker, &tree, "not a receipt");
        assert!(admission(hq.path(), Some(&commit)).receipt.is_none());
        publish(&worker, &tree, &"x".repeat(600));
        let big = admission(hq.path(), Some(&commit));
        assert!(big.reason.unwrap().contains("unexpected size"));
        publish(&worker, &tree, &format!("{tree}\n{fingerprint}\n123\n"));
        let carried = admission(hq.path(), Some(&commit));
        assert_eq!(carried.receipt, Some(receipt(&tree, &fingerprint, 123)));
        assert!(carried.reason.is_none());
        assert!(
            !hq.path().join(".git/ac-verify/receipts").exists(),
            "a carried receipt must not be copied into the checkout's own receipts"
        );
    }
}
