use super::{Result, command, env, fs, output, run, suite};
use std::{path::Path, process::Command};

pub fn invoked(argv: &[String]) -> bool {
    Path::new(&argv[0])
        .file_name()
        .is_some_and(|name| name == "pre-commit")
}

pub fn guard() -> Result {
    let status = command("git")
        .args([
            "diff",
            "--cached",
            "--quiet",
            "--no-ext-diff",
            "--no-renames",
            "--",
            ":(top,literal)AGENTS.md",
        ])
        .status()?;
    match status.code() {
        Some(0) => Ok(()),
        Some(1) => Err("AGENTS.md is a protected entry point. Remove it from this commit. Deliberate changes require an explicit hook bypass.".into()),
        _ => Err("Could not inspect the staged AGENTS.md change. Commit stopped.".into()),
    }
}

pub fn install() -> Result {
    let config = command("git")
        .args(["config", "--get", "core.hooksPath"])
        .output()?;
    let current = String::from_utf8(config.stdout)?;
    match (config.status.code(), current.trim_end()) {
        (Some(1), "") | (Some(0), ".githooks") => (),
        _ => return Err(format!(
            "Cannot install over core.hooksPath {current:?}. Integrate the AGENTS.md guard there."
        )
        .into()),
    }
    if current.is_empty() {
        run(command("git").args(["config", "--local", "core.hooksPath", ".githooks"]))?;
    }
    Ok(())
}

pub fn test(hosted: bool) -> Result {
    run(suite(
        env::current_exe()?.to_str().ok_or("Invalid executable")?,
        hosted,
    )?
    .arg("self-test"))
}

pub fn cases() -> Result {
    let tmp = tempfile::tempdir()?;
    let repo = tmp.path();
    let child = |bin: &Path| {
        let mut cmd = Command::new(bin);
        cmd.current_dir(repo)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", repo.join("global-config"));
        cmd
    };
    let git = |args: &[&str]| output(child(Path::new("git")).args(args));
    let hooks = || output(child(&env::current_exe()?).arg("hooks"));
    git(&["init", "-q"])?;
    git(&["config", "user.name", "Hook test"])?;
    git(&["config", "user.email", "hook@localhost"])?;
    fs::write(repo.join("AGENTS.md"), "protected")?;
    fs::write(repo.join("ordinary"), "original")?;
    git(&["add", "AGENTS.md", "ordinary"])?;
    git(&["commit", "-qm", "initial"])?;
    fs::create_dir(repo.join(".githooks"))?;
    fs::copy(env::current_exe()?, repo.join(".githooks/pre-commit"))?;
    git(&["config", "--global", "core.hooksPath", "global-hooks"])?;
    assert!(hooks().is_err());
    assert_eq!(git(&["config", "--get", "core.hooksPath"])?, "global-hooks");
    git(&["config", "--global", "--unset", "core.hooksPath"])?;
    hooks()?;
    hooks()?;
    assert_eq!(
        git(&["config", "--local", "--get", "core.hooksPath"])?,
        ".githooks"
    );
    fs::write(repo.join("AGENTS.md"), "unstaged")?;
    fs::write(repo.join("ordinary"), "changed")?;
    git(&["add", "ordinary"])?;
    git(&["commit", "-qm", "ordinary"])?;
    let head = git(&["rev-parse", "HEAD"])?;
    for action in ["edit", "delete", "rename", "explicit"] {
        let mut args = vec!["commit", "-qm", action];
        match action {
            "edit" => {
                fs::write(repo.join("ordinary"), "another")?;
                git(&["add", "AGENTS.md", "ordinary"])?;
            }
            "delete" => {
                git(&["rm", "AGENTS.md"])?;
            }
            "rename" => {
                git(&["mv", "AGENTS.md", "renamed"])?;
            }
            _ => {
                fs::write(repo.join("AGENTS.md"), "explicit")?;
                args.extend(["--", "AGENTS.md"]);
            }
        }
        assert!(
            git(&args)
                .unwrap_err()
                .to_string()
                .contains("protected entry point")
        );
        assert_eq!(git(&["rev-parse", "HEAD"])?, head);
        git(&["reset", "--hard", "HEAD"])?;
    }
    git(&["config", "--local", "core.hooksPath", "custom-hooks"])?;
    assert!(hooks().is_err());
    assert_eq!(git(&["config", "--get", "core.hooksPath"])?, "custom-hooks");
    println!("Pre-commit hook checks passed.");
    Ok(())
}
