use super::*;
use crate::storage::digest;

const NOTE: &str = "note.md";
const OLD: &str = concat!("old@", "example.invalid");

struct Repo(tempfile::TempDir);

impl Repo {
    fn git(&self, args: &[&str]) -> String {
        self.git_as(args, &[])
    }

    fn git_as(&self, args: &[&str], overrides: &[(&str, &str)]) -> String {
        let output = ac_agents::worker_identity(&mut Command::new("git"))
            .current_dir(self.0.path())
            .envs(overrides.iter().copied())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn write(&self, file: &str, value: &str) {
        let path = self.0.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value).unwrap();
    }

    fn exception(&self, value: &str) {
        self.write(NOTE, value);
        self.write(
            FILE,
            &format!("{NOTE}\temail\t{}\tmain\n", digest(value.as_bytes())),
        );
    }

    fn commit(&self) -> String {
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", "fixture"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn new() -> Self {
        let repo = Self(tempfile::tempdir().unwrap());
        repo.git(&["init", "-qb", "main"]);
        repo.exception(OLD);
        repo.commit();
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo
    }

    fn admitted(&self, tip: &str) -> Result<bool> {
        push(self.0.path(), tip)
    }

    fn hook(&self, tip: &str, destination: &str) -> Result<bool> {
        let record = format!("HEAD {tip} refs/heads/{destination} {}", "0".repeat(40));
        hook_record(self.0.path(), &record)
    }
}

#[test]
fn public_worker_push_checks_both_raw_identities_without_disclosing_them() {
    let repo = Repo::new();
    let other = concat!("other@", "example.invalid");
    for (key, value, role) in [
        ("GIT_AUTHOR_NAME", "Other", "author"),
        ("GIT_AUTHOR_EMAIL", other, "author"),
        ("GIT_COMMITTER_NAME", "Other", "committer"),
        ("GIT_COMMITTER_EMAIL", other, "committer"),
    ] {
        let tip = repo.git_as(
            &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "fixture"],
            &[(key, value)],
        );
        let error = repo.admitted(&tip).unwrap_err().to_string();
        assert!(error.contains(&tip) && error.contains(role));
        assert!(!error.contains(value));
    }
}

#[test]
fn public_worker_destinations_reject_a_replaced_ancestor_under_a_clean_merge() {
    let repo = Repo::new();
    let hidden = repo.git_as(
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "side"],
        &[("GIT_AUTHOR_NAME", "Other")],
    );
    let safe = repo.git(&["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "safe"]);
    let tip = repo.git(&[
        "commit-tree",
        "HEAD^{tree}",
        "-p",
        &safe,
        "-p",
        &hidden,
        "-m",
        "merge",
    ]);
    repo.git(&["replace", &hidden, &safe]);
    assert!(repo.admitted(&safe).unwrap());
    assert!(
        repo.admitted(&tip)
            .unwrap_err()
            .to_string()
            .contains(&hidden)
    );
    for destination in ["worker/sample@task", "ac-report-fixture", "handoff/sample"] {
        assert!(repo.hook(&safe, destination).unwrap());
        let error = repo.hook(&tip, destination).unwrap_err().to_string();
        assert!(error.contains(&hidden));
        assert!(repo.hook(&"0".repeat(40), destination).unwrap());
    }
    assert!(repo.hook(&tip, "feature").unwrap());
    let mut general = Check::new(repo.0.path(), Scope::General).unwrap();
    assert!(general.history("HEAD", &tip).unwrap());
    repo.write(".git/info/grafts", &format!("{tip} {safe}\n"));
    assert!(
        repo.admitted(&tip)
            .unwrap_err()
            .to_string()
            .contains(&hidden)
    );
    repo.git(&["update-ref", "refs/remotes/origin/main", &hidden]);
    assert!(repo.admitted(&tip).unwrap());
}

#[test]
fn private_classes_are_named_without_echoing_values() {
    let mut scanner = Scanner::from_settings("MACHINE=desk-42");
    for (kind, text) in [
        ("home", concat!("/home/", "sample")),
        ("home", concat!("/Users/", "sample/x")),
        ("home", concat!("/Users/", "\u{d14c}\u{c2a4}\u{d2b8}/x")),
        ("email", concat!("user+tag@", "example.invalid")),
        ("email", concat!("_user@", "example.invalid_")),
        ("email", concat!("user@", "example.invalid9")),
        ("email", concat!("user@", "1.2.3.example.invalid")),
        (
            "email",
            concat!("tool", "@7.1.0-beta.next.", "user@", "example.invalid"),
        ),
        (
            "email",
            concat!("tool", "@7.1.0-beta.next user@", "example.invalid"),
        ),
        ("machine", "ssh DESK-42"),
        ("tailnet", concat!("node.sample.", "ts.net:42")),
    ] {
        let hits = scanner.inspect(text.as_bytes());
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].1, kind);
        assert!(!hits[0].2.contains(text));
    }
    let package = concat!("tool", "@7.1.0-beta.next.9");
    assert!(scanner.inspect(package.as_bytes()).is_empty());
}

#[test]
fn public_check_covers_cleaned_history_and_both_manuscripts() {
    for name in [
        "Commander Remarks.md",
        "Company Architecture.md",
        "other.md",
    ] {
        let repo = Repo::new();
        repo.write("guide.md", "safe");
        let clean = repo.commit();
        assert!(repo.admitted(&clean).unwrap());
        let path = format!("docs/wiki/{name}");
        repo.write(&path, "synthetic");
        repo.commit();
        repo.git(&["rm", &path]);
        let tip = repo.commit();
        let error = repo.admitted(&tip).unwrap_err();
        assert!(error.to_string().contains(&path));
        assert!(
            repo.hook(&tip, "feature")
                .unwrap_err()
                .to_string()
                .contains(&path)
        );
        repo.git(&["update-ref", "refs/remotes/origin/main", &tip]);
        assert!(
            Check::new(repo.0.path(), Scope::General)
                .unwrap()
                .history(&clean, &tip)
                .is_err()
        );
    }
}

#[test]
fn public_inventory_rejects_substitution_growth_and_stale_rows() {
    let repo = Repo::new();
    repo.exception(concat!("other@", "example.invalid"));
    assert!(!repo.admitted(&repo.commit()).unwrap());
    let repo = Repo::new();
    repo.write(NOTE, &format!("{OLD}\n{OLD}"));
    let row = fs::read_to_string(repo.0.path().join(FILE)).unwrap();
    repo.write(FILE, &row.repeat(2));
    assert!(!repo.admitted(&repo.commit()).unwrap());
    let repo = Repo::new();
    repo.write(NOTE, "clean");
    assert!(!repo.admitted(&repo.commit()).unwrap());
    let repo = Repo::new();
    repo.git(&["rm", FILE]);
    let error = repo.admitted(&repo.commit()).unwrap_err();
    assert!(error.to_string().contains(FILE));
}

#[test]
fn public_inventory_cannot_return_after_cleanup_even_on_a_merge() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.write(NOTE, "clean");
    repo.write(FILE, "");
    let cleaned = repo.commit();
    assert!(repo.admitted(&cleaned).unwrap());
    repo.exception(OLD);
    assert!(!repo.admitted(&repo.commit()).unwrap());
    let merged = repo.git(&[
        "commit-tree",
        "HEAD^{tree}",
        "-p",
        &base,
        "-p",
        &cleaned,
        "-m",
        "merge",
    ]);
    assert!(!repo.admitted(&merged).unwrap());
}

#[test]
fn public_rollout_checks_history_before_the_inventory_existed() {
    let repo = Repo(tempfile::tempdir().unwrap());
    repo.git(&["init", "-qb", "main"]);
    repo.write(NOTE, "public");
    let base = repo.commit();
    repo.write(FILE, "");
    let adopted = repo.commit();
    let mut check = Check::new(repo.0.path(), Scope::General).unwrap();
    check.baseline = Some(check.snapshot(Some(&base)).unwrap().found);
    assert!(check.history(&base, &base).is_err());

    repo.git(&["switch", "-qc", "old", &base]);
    repo.write("guide.md", "public");
    let old = repo.commit();
    assert!(
        check
            .history(&base, &old)
            .unwrap_err()
            .to_string()
            .contains(FILE)
    );
    repo.git(&["merge", "-q", "--no-edit", &adopted]);
    assert!(check.history(&adopted, "HEAD").unwrap());

    repo.git(&["switch", "-qc", "private", &base]);
    repo.write(NOTE, OLD);
    repo.commit();
    repo.write(NOTE, "public");
    repo.commit();
    repo.git(&["merge", "-q", "--no-edit", &adopted]);
    assert!(!check.history(&adopted, "HEAD").unwrap());

    repo.git(&["switch", "-q", "main"]);
    repo.git(&["rm", FILE]);
    repo.commit();
    repo.write(FILE, "");
    repo.commit();
    assert!(
        check
            .history(&adopted, "HEAD")
            .unwrap_err()
            .to_string()
            .contains("deleted")
    );
}

#[test]
fn batched_hits_keep_their_paths_line_numbers_and_configured_labels() {
    let mut scanner = Scanner::from_settings("MAIN=sample-runner");
    let samples: &[&[u8]] = &[
        b"plain",
        b"text\nSAMPLE-RUNNER",
        OLD.as_bytes(),
        b"\0\xff",
        b"also plain",
    ];
    let files: Vec<_> = samples.iter().copied().cycle().take(67).collect();
    let batched = scanner.batch(&files);
    let expected: Vec<_> = files.iter().map(|file| scanner.inspect(file)).collect();
    assert_eq!(batched, expected);
}
