use super::*;
use std::{fs, os::unix::fs::symlink};

const XTASK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/xtask/debug/xtask"
);

pub(crate) fn fixture(root: &Path) -> Command {
    let repo = root.join("repo");
    for directory in [
        "web/node_modules",
        "vendor/overlord/web",
        "target/release",
        "bin",
        "tools",
        ".tools",
    ] {
        fs::create_dir_all(repo.join(directory)).unwrap();
    }
    fs::write(
        repo.join(".gitignore"),
        "bin/\ntarget/\n.tools/\nweb/node_modules/\nvendor/overlord/node_modules/\n",
    )
    .unwrap();
    installer(&repo);
    fs::write(repo.join("pnpm-lock.yaml"), "new").unwrap();
    fs::write(
        repo.join("pnpm-workspace.yaml"),
        include_str!("../../../../../pnpm-workspace.yaml"),
    )
    .unwrap();
    for file in [
        "package.json",
        "web/package.json",
        "vendor/overlord/package.json",
    ] {
        fs::write(repo.join(file), "").unwrap();
    }
    fs::write(repo.join("vendor/overlord/web/data"), "data").unwrap();
    fs::write(repo.join("web/node_modules/linked"), "old").unwrap();
    symlink(
        repo.join("web/node_modules/linked"),
        root.join("worker-link"),
    )
    .unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@localhost",
        "commit",
        "-qm",
        "fixture",
    ]);
    for path in ["bin/cargo", "bin/pnpm", "target/release/ac"] {
        fixture_link(&repo.join(path));
    }
    let mut command = Command::new(repo.join("install.sh"));
    command
        .current_dir(&repo)
        .env("PATH", format!("{}/bin:/usr/bin:/bin", repo.display()))
        .env("AC_STORE", root.join("store"))
        .env("XTASK", XTASK);
    command
}

#[test]
fn refreshes_pins_and_stages_locked_web_without_replacing_worker_modules() {
    let w = Workspace::new();
    let root = w.directory.path();
    let mut install = fixture(root);
    let result = install.env("OUTCOME", "success").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read_to_string(root.join("worker-link")).unwrap(), "old");
    assert_eq!(
        fs::read_to_string(w.store.join("calls")).unwrap(),
        "bootstrap-tools\nformal\ncontext-hook-build\n"
    );
    assert!(!root.join("repo/.tools/upgrade-stage").exists());
}

#[test]
fn a_descendant_holding_the_output_pipe_does_not_hold_the_upgrade() {
    let w = Workspace::new();
    let mut install = fixture(w.directory.path());
    let marker = w.directory.path().join("linger");
    let id = "d".repeat(32);
    install.env("LINGER", &marker).env("INVOCATION_ID", &id);
    for outcome in ["context-hook-build", "success"] {
        let started = std::time::Instant::now();
        let result = install.env("OUTCOME", outcome).output().unwrap();
        assert!(started.elapsed().as_secs() < 45, "{outcome} waited");
        assert_eq!(result.status.success(), outcome == "success", "{outcome}");
    }
    let summary = w
        .store
        .join(format!("runtime/landing-install-summary-{id}"));
    assert_eq!(
        fs::read_to_string(summary).unwrap(),
        "cargo xtask context-hook-build\t1\tother\n"
    );
    for pid in fs::read_to_string(marker).unwrap().lines() {
        assert!(
            Command::new("kill").arg(pid).status().unwrap().success(),
            "the child did not outlive its command"
        );
    }
}

#[test]
fn a_second_upgrade_stops_before_the_stage_while_one_runs() {
    let w = Workspace::new();
    let mut install = fixture(w.directory.path());
    fs::create_dir_all(w.store.join("runtime")).unwrap();
    let running = fs::File::create(w.store.join("runtime/upgrade.lock")).unwrap();
    rustix::fs::flock(
        &running,
        rustix::fs::FlockOperation::NonBlockingLockExclusive,
    )
    .unwrap();
    let pending = w.store.join("runtime/upgrade-pending");
    fs::write(&pending, "2026-12-21T02:38:00Z running-upgrade\n").unwrap();
    let refused = install.env("OUTCOME", "success").output().unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("Another upgrade is running"));
    assert!(!w.store.join("calls").exists());
    assert_eq!(
        fs::read_to_string(&pending).unwrap(),
        "2026-12-21T02:38:00Z running-upgrade\n"
    );
    drop(running);
    let result = install.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn failed_install_survives_restart_until_a_verified_upgrade() {
    let mut w = Workspace::new();
    let mut install = fixture(w.directory.path());
    let pending = |w: &Workspace| {
        w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["subject"] == "Workspace upgrade" && row["level"] == "attention")
    };
    assert!(!pending(&w));
    let revision = w.store.join("runtime/current/revision");
    fs::create_dir_all(revision.parent().unwrap()).unwrap();
    fs::write(&revision, "previous").unwrap();
    let bin = w.directory.path().join("repo/bin");
    let without_pnpm = w.directory.path().join("without-pnpm");
    fs::create_dir(&without_pnpm).unwrap();
    symlink(bin.join("cargo"), without_pnpm.join("cargo")).unwrap();
    for tool in ["date", "flock", "git", "mkdir", "mv", "tar"] {
        if let Some(found) = ["/usr/bin", "/bin"]
            .map(|dir| Path::new(dir).join(tool))
            .into_iter()
            .find(|file| file.is_file())
        {
            symlink(found, without_pnpm.join(tool)).unwrap();
        }
    }
    for outcome in [
        "compiler",
        "pnpm",
        "dependency",
        "formal",
        "release",
        "assets",
        "revision",
        "error",
        "wrong",
    ] {
        if outcome == "revision" {
            install.env(
                "AC_UPGRADE_REVISION",
                "0000000000000000000000000000000000000000",
            );
        } else {
            install.env_remove("AC_UPGRADE_REVISION");
        }
        let id = "a".repeat(32);
        if matches!(outcome, "pnpm" | "dependency" | "release") {
            install.env("INVOCATION_ID", &id);
        } else {
            install.env_remove("INVOCATION_ID");
        }
        let path = if outcome == "pnpm" {
            without_pnpm.display().to_string()
        } else {
            format!("{}:/usr/bin:/bin", bin.display())
        };
        let result = install
            .env("PATH", path)
            .env("OUTCOME", outcome)
            .output()
            .unwrap();
        if let Some((summary, detail)) = match outcome {
            "pnpm" => Some((
                "pnpm install --frozen-lockfile\tunknown\tmissing\n",
                "pnpm is not on PATH",
            )),
            "dependency" => Some(("pnpm install --frozen-lockfile\t1\tother\n", "SYNTHETIC")),
            "release" => Some(("cargo build\t1\tmissing\n", "SYNTHETIC")),
            _ => None,
        } {
            let runtime = w.store.join("runtime");
            assert_eq!(
                fs::read_to_string(runtime.join(format!("landing-install-summary-{id}"))).unwrap(),
                summary
            );
            assert!(
                fs::read_to_string(runtime.join(format!("landing-install-diagnostic-{id}")))
                    .unwrap()
                    .contains(detail)
            );
            fs::remove_file(runtime.join(format!("landing-install-summary-{id}"))).unwrap();
            fs::remove_file(runtime.join(format!("landing-install-diagnostic-{id}"))).unwrap();
        }
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stdout).contains("Installed "));
        assert!(pending(&w));
        assert_eq!(
            fs::read_to_string(&revision).unwrap() != "previous",
            matches!(outcome, "error" | "wrong"),
            "{outcome}"
        );
        assert_eq!(
            fs::read_to_string(w.directory.path().join("worker-link")).unwrap(),
            "old"
        );
        if outcome == "compiler" {
            w.stop();
            w.start();
            assert!(pending(&w));
        }
        assert!(
            !w.directory
                .path()
                .join("repo/.tools/upgrade-stage")
                .exists()
        );
    }
    w.stop();
    w.start();
    assert!(pending(&w));
    let result = install.env("OUTCOME", "success").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("Installed "));
    assert!(!pending(&w));
    let first = fs::read_to_string(&revision).unwrap();
    let repo = w.directory.path().join("repo");
    assert!(
        Command::new("git")
            .current_dir(&repo)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@localhost",
                "commit",
                "--allow-empty",
                "-qm",
                "next"
            ])
            .status()
            .unwrap()
            .success()
    );
    assert!(install.output().unwrap().status.success());
    let next = Command::new("git")
        .current_dir(&repo)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let installed = fs::read_to_string(&revision).unwrap();
    assert_ne!(installed, first);
    assert_eq!(installed, String::from_utf8(next.stdout).unwrap().trim());
    assert!(!pending(&w));
}

#[test]
fn installing_packages_follows_the_lock_and_never_reaches_through_a_link() {
    let w = Workspace::new();
    let root = w.directory.path();
    let _install = fixture(root);
    let repo = root.join("repo");
    let web = repo.join("web/node_modules");
    let vendor = repo.join("vendor/overlord/node_modules");
    fs::create_dir(&vendor).unwrap();
    for tree in [&web, &vendor] {
        fs::write(tree.join(".package-lock.json"), "npm").unwrap();
    }
    let run = |target: &str, outcome: &str| {
        Command::new(XTASK)
            .current_dir(&repo)
            .env("PATH", repo.join("bin"))
            .env("AC_STORE", &w.store)
            .env("OUTCOME", outcome)
            .arg(target)
            .output()
            .unwrap()
    };
    let install = |target: &str, outcome: &str| {
        let result = run(target, outcome);
        let untracked = Command::new("git")
            .current_dir(&repo)
            .args(["ls-files", "--others", "--exclude-standard"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(untracked.stdout).unwrap(), "", "{target}");
        result
    };
    let installed = |tree: &Path| fs::read_to_string(tree.join(".bin/lock")).unwrap();
    let pnpm = repo.join("bin/pnpm");
    let hidden = repo.join("bin/hidden");
    for target in ["overlord-web", "web-bootstrap"] {
        fs::rename(&pnpm, &hidden).unwrap();
        let missing = install(target, "success");
        fs::rename(&hidden, &pnpm).unwrap();
        assert!(String::from_utf8_lossy(&missing.stderr).contains("pnpm is not on PATH"));
        assert!(!missing.status.success() && !install(target, "fetch").status.success());
        assert!(web.join("linked").is_file() && vendor.join(".package-lock.json").is_file());
    }
    install("overlord-web", "success");
    assert!(!vendor.join(".package-lock.json").exists());
    assert_eq!(installed(&vendor), "new");
    assert_eq!(fs::read_to_string(root.join("worker-link")).unwrap(), "old");
    assert!(install("web-bootstrap", "success").status.success());
    assert!(!web.join("linked").exists());
    for lock in ["new", "newer"] {
        fs::write(repo.join("pnpm-lock.yaml"), lock).unwrap();
        assert!(install("web-bootstrap", "success").status.success());
        assert_eq!([installed(&web), installed(&vendor)], [lock, lock]);
    }

    let primary = root.join("primary");
    let kept = [
        "node_modules/.package-lock.json",
        "overlord/node_modules/.package-lock.json",
        "@scope/package",
    ]
    .map(|file| primary.join(file));
    for file in &kept {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "main checkout").unwrap();
    }
    let intact = |case: &str| {
        for file in &kept {
            assert_eq!(fs::read_to_string(file).unwrap(), "main checkout", "{case}");
        }
        assert_eq!(fs::read_dir(&primary).unwrap().count(), 3, "{case}");
        let scope = primary.join("@scope");
        assert_eq!(fs::read_dir(scope).unwrap().count(), 1, "{case}");
    };
    let aside = root.join("aside");
    for (linked, target) in [
        ("web", "web-bootstrap"),
        ("vendor", "web-bootstrap"),
        ("vendor/overlord", "overlord-web"),
        ("node_modules", "web-bootstrap"),
        ("node_modules/.pnpm", "web-bootstrap"),
        ("web/node_modules", "workspace-view"),
    ] {
        let path = repo.join(linked);
        fs::rename(&path, &aside).unwrap();
        symlink(&primary, &path).unwrap();
        let refused = run(target, "success");
        assert!(!refused.status.success(), "{linked}");
        let message = String::from_utf8_lossy(&refused.stderr);
        assert!(message.contains("reached through a link"), "{message}");
        intact(linked);
        fs::remove_file(&path).unwrap();
        fs::rename(&aside, &path).unwrap();
    }
    fs::remove_dir_all(&web).unwrap();
    symlink(&primary, &web).unwrap();
    assert!(install("web-bootstrap", "success").status.success());
    assert!(!web.is_symlink());
    symlink(primary.join("@scope"), web.join("@scope")).unwrap();
    assert!(install("web-bootstrap", "success").status.success());
    assert!(!web.join("@scope").exists());
    intact("replaced links");
    let both = "--filter=./web --filter=./vendor/overlord\n";
    assert_eq!(
        fs::read_to_string(w.store.join("calls")).unwrap(),
        format!("--filter=./vendor/overlord\n{}", both.repeat(5))
    );
}
