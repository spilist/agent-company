use super::*;
#[test]
fn public_report_checks_the_selected_commit_before_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let out = ac_agents::worker_identity(&mut Command::new("git"))
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-qb", "main"]);
    git(&["init", "--bare", "-q", ".git/remote"]);
    git(&["remote", "add", "origin", ".git/remote"]);
    fs::create_dir(root.join("tools")).unwrap();
    fs::write(root.join("tools/public-exceptions.txt"), "").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "base"]);
    git(&["push", "origin", "main"]);
    let reference = "refs/heads/report";
    git(&[
        "commit",
        "-qm",
        "local revision",
        "--allow-empty",
        "--author=Fixture <fixture>",
    ]);
    let local = git(&["rev-parse", "HEAD"]);
    git(&["commit", "-qm", "follow-up", "--allow-empty"]);
    let tip = git(&["rev-parse", "HEAD"]);
    git(&["switch", "--detach", "main~2"]);
    let send = |commit: &str| {
        push_report(
            "spilist/agent-company",
            root,
            Path::new("git"),
            commit,
            reference,
            || panic!("Ineligible history reached the last review check"),
        )
        .unwrap_err()
        .to_string()
    };
    let error = send(&tip);
    assert!(error.contains(&local) && !error.contains("Fixture"));
    assert!(git(&["ls-remote", "origin", reference]).is_empty());
    fs::create_dir_all(root.join("docs/wiki")).unwrap();
    fs::write(root.join("docs/wiki/draft.md"), "fixture").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "draft"]);
    let draft = git(&["rev-parse", "HEAD"]);
    git(&["switch", "--detach", "HEAD~1"]);
    assert!(send(&draft).contains("draft.md"));
    assert!(git(&["ls-remote", "origin", reference]).is_empty());
}
