use super::super::*;

#[ignore = "requires the host Lean toolchain"]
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
    regenerate(&repo, "journalspec");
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
    regenerate(&repo, "dutyspec");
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
    regenerate(&repo, "docspec");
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
    regenerate(&repo, "issuespec");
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
        error.contains("changed outside its sampled rule data"),
        "{error}"
    );
}

fn regenerate(repo: &Path, executable: &str) {
    let spec = SPECS
        .iter()
        .find(|spec| spec.executable == executable)
        .unwrap();
    assert!(
        Command::new(sampling::lake())
            .args(["-d", spec.root, "exe", executable, "generate"])
            .current_dir(repo)
            .status()
            .unwrap()
            .success()
    );
}
