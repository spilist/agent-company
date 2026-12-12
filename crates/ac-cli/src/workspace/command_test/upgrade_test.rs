use super::*;

fn git_repo(root: &std::path::Path, files: &[(&str, &str)]) -> String {
    std::fs::create_dir_all(root).unwrap();
    let run = |args: &[&str]| {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        );
    };
    run(&["init", "-q"]);
    run(&["config", "user.email", "t@example.test"]);
    run(&["config", "user.name", "Fixture"]);
    for (path, bytes) in files {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, bytes).unwrap();
    }
    run(&["add", "extensions/muse"]);
    run(&["commit", "-qm", "ext"]);
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn upgrade_syncs_muse_extension_to_the_installed_revision() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let repo = root.join("repo");
    let rev = git_repo(
        &repo,
        &[
            ("extensions/muse/extension.json", "{\"v\":1}"),
            ("extensions/muse/observe.py", "v1\n"),
        ],
    );
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    let settings = root.join("workspace.env");
    std::fs::write(&settings, "STORE=/store\n").unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let fake = root.join("systemctl");
    std::fs::write(&fake, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let overlord = root.join("overlord");
    let installed = overlord.join("extensions/muse");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(
        overlord.join("extensions.json"),
        "{\"extensions\":{\"muse\":{\"enabled\":true}}}",
    )
    .unwrap();
    std::fs::write(installed.join("observe.py"), "stale\n").unwrap();
    std::fs::write(installed.join("extension.json"), "{\"v\":1}").unwrap();
    let upgrade = |rev: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .current_dir(&repo)
            .env("AC_SYSTEMCTL", &fake)
            .env("OVERLORD_CONFIG_DIR", &overlord)
            .env("PATH", "/usr/bin:/bin")
            .args(["workspace", "upgrade"])
            .args([&store, &settings, &assets])
            .arg(rev)
            .output()
            .unwrap()
    };
    let absent = upgrade(&rev);
    assert!(
        !absent.status.success(),
        "upgrade accepted an empty active unit list"
    );
    assert!(String::from_utf8_lossy(&absent.stderr).contains("agent-company-workspace.service"));
    assert!(!store.join("runtime/current").exists());
    std::fs::write(&fake, "#!/bin/sh\necho agent-company-watch@a.service\n").unwrap();
    assert!(!upgrade(&rev).status.success());
    assert!(!store.join("runtime/current").exists());
    std::fs::write(
        &fake,
        "#!/bin/sh\nif [ \"$2\" = list-units ]; then echo agent-company-workspace.service; fi\n",
    )
    .unwrap();
    let damaged = store.join("runtime/releases").join(&rev);
    std::fs::create_dir_all(&damaged).unwrap();
    std::fs::write(damaged.join("ac"), "fixture").unwrap();
    std::fs::write(damaged.join("revision"), "wrong").unwrap();
    assert!(!upgrade(&rev).status.success());
    assert!(!store.join("runtime/current").exists());
    assert!(!store.join("backups").exists());
    std::fs::remove_dir_all(damaged).unwrap();
    let done = upgrade(&rev);
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(installed.join("observe.py")).unwrap(),
        "v1\n"
    );
    assert_eq!(
        std::fs::read_to_string(installed.join("extension.json")).unwrap(),
        "{\"v\":1}"
    );
    assert!(
        !out.contains("reload"),
        "no reload without manifest change: {out}"
    );
    assert!(
        !std::fs::read_to_string(&settings)
            .unwrap()
            .contains("AC_REPOSITORY"),
        "the checkout an upgrade ran from is never saved as the repository"
    );
    let rev2 = git_repo(
        &repo,
        &[
            ("extensions/muse/extension.json", "{\"v\":2}"),
            ("extensions/muse/observe.py", "v1\n"),
        ],
    );
    let changed = upgrade(&rev2);
    let changed_out = String::from_utf8_lossy(&changed.stdout);
    assert!(changed.status.success());
    assert!(
        changed_out.contains("reload"),
        "manifest change is named: {changed_out}"
    );
    assert_eq!(
        std::fs::read_to_string(installed.join("extension.json")).unwrap(),
        "{\"v\":2}"
    );
}

#[test]
fn upgrade_backs_up_what_changes_switches_the_release_and_keeps_two_releases_and_three_backups() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    for made in [
        "evidence",
        "runtime/releases/old-a",
        "runtime/releases/old-b",
        "credentials",
        "backups",
    ] {
        std::fs::create_dir_all(store.join(made)).unwrap();
    }
    for index in 0..4 {
        std::fs::create_dir_all(
            store.join(format!("backups/000000000{index}-before-aaaaaaaaaaaa")),
        )
        .unwrap();
    }
    std::fs::create_dir_all(store.join("backups/before-something-else")).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    std::fs::write(store.join("credentials/a.key"), "secret").unwrap();
    std::fs::write(store.join("evidence/large"), "write-once").unwrap();
    std::os::unix::fs::symlink(
        store.join("runtime/releases/old-b"),
        store.join("runtime/current"),
    )
    .unwrap();
    let settings = root.join("workspace.env");
    let installed = "# ac machine settings, written by `ac workspace init`; machine-local, never committed.\nMACHINE=host1\nTAILNET=tail1.ts.net\nCOMMANDER_LOGIN=op@example.com\nMAIN=host1\nSTORE=/store\nASSETS=/old/workspace\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:9\nCLIS=codex\nACCOUNT=codex2\n# Derived from the values above; stored so the service can read them, recomputed by init --check.\nAC_ORIGIN=https://host1.tail1.ts.net\nAC_COMMANDER_LOGIN=op@example.com\nAC_OVERLORD_PAGE=https://host1.tail1.ts.net:7377\nAC_STORE=/store\nAC_ASSETS=/old/workspace\nAC_BIND=127.0.0.1:4817\nAC_OVERLORD=http://127.0.0.1:9\nENDPOINT=https://host1.tail1.ts.net/agent-company\nPEER_ORIGIN=https://host1.tail1.ts.net:7377\nAC_REPOSITORY=keepme\n# keep me\n";
    std::fs::write(&settings, installed).unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(assets.join("_app")).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let log = root.join("systemctl.log");
    let fake = root.join("systemctl");
    std::fs::write(&fake, format!("#!/bin/sh\necho \"$*\" >> {log}\ncase \"$2\" in\n  list-units) printf 'agent-company-workspace.service loaded active running x\\nagent-company-watch@a.service loaded active running y\\n' ;;\n  is-active) [ \"$4\" = agent-company-watch@a.service ] && [ \"$(grep -c 'is-active --quiet agent-company-watch' {log})\" -lt 2 ] && exit 3; [ -e {down} ] && exit 3 ;;\nesac\nexit 0\n", log = log.display(), down = root.join("down").display())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let bin = root.join("bin");
    std::fs::create_dir(&bin).unwrap();
    let old_ac = bin.join("ac");
    let shared = root.join("shared-ac");
    std::fs::write(&shared, "old ac").unwrap();
    std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(&shared, &old_ac).unwrap();
    let path = std::env::join_paths([
        bin.as_path(),
        std::path::Path::new("/usr/bin"),
        std::path::Path::new("/bin"),
    ])
    .unwrap();
    let upgrade = |revision: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("AC_SYSTEMCTL", &fake)
            .env("OVERLORD_CONFIG_DIR", root.join("overlord"))
            .env("PATH", &path)
            .env("AC_UPGRADE_WAIT_SECONDS", "4")
            .args(["workspace", "upgrade"])
            .args([&store, &settings, &assets])
            .arg(revision)
            .output()
            .unwrap()
    };
    let names = |path: &str| {
        let mut found: Vec<String> = std::fs::read_dir(store.join(path))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        found.sort();
        found
    };
    let done = upgrade("0123456789abcdef");
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert_eq!(names("runtime/releases"), ["0123456789abcdef", "old-b"]);
    let current = std::fs::read_link(store.join("runtime/current")).unwrap();
    assert!(current.ends_with("0123456789abcdef"));
    assert!(current.join("ac").is_file() && current.join("workspace/index.html").is_file());
    let upgraded = installed.replace(
        "/old/workspace",
        &current.join("workspace").display().to_string(),
    );
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), upgraded);
    // A real init after the upgrade must not resurrect the old release: the
    // two asset lines stay at the new release path and unknown lines stay.
    let init = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "init"])
        .arg(&settings)
        .args(["--tailnet", "tail2.ts.net"])
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stdout)
    );
    assert!(
        String::from_utf8_lossy(&init.stdout)
            .contains(&format!("restore: cp {}.bak", settings.display()))
    );
    assert_eq!(
        std::fs::read_to_string(format!("{}.bak", settings.display())).unwrap(),
        upgraded
    );
    let after_init = std::fs::read_to_string(&settings).unwrap();
    assert!(after_init.contains(&format!("ASSETS={}", current.join("workspace").display())));
    assert!(after_init.contains(&format!(
        "AC_ASSETS={}",
        current.join("workspace").display()
    )));
    assert!(after_init.contains("AC_REPOSITORY=keepme\n# keep me\n"));
    assert!(after_init.contains("AC_ORIGIN=https://host1.tail2.ts.net\n"));
    let init_check = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("OVERLORD_CONFIG_DIR", root.join("overlord"))
        .env("PATH", &bin)
        .args(["workspace", "init"])
        .arg(&settings)
        .args(["--check"])
        .output()
        .unwrap();
    let check_out = String::from_utf8_lossy(&init_check.stdout);
    assert!(
        !check_out.contains("MISMATCH AC_ASSETS"),
        "init keeps the new release: {check_out}"
    );
    assert!(current.join("workspace").is_dir());
    let backups = names("backups");
    assert_eq!(backups.len(), 4, "{backups:?}");
    assert!(backups.contains(&"before-something-else".to_string()));
    assert!(!backups.contains(&"0000000000-before-aaaaaaaaaaaa".to_string()));
    let newest = store.join("backups").join(
        backups
            .iter()
            .rfind(|n| n.ends_with("-before-0123456789ab"))
            .unwrap(),
    );
    assert_eq!(
        std::fs::read_to_string(newest.join("store/journal.sqlite3")).unwrap(),
        "journal"
    );
    assert_eq!(
        std::fs::read_to_string(newest.join("store/credentials/a.key")).unwrap(),
        "secret"
    );
    assert!(!newest.join("store/evidence").exists() && !newest.join("store/runtime").exists());
    assert_eq!(std::fs::read(newest.join("path-ac")).unwrap(), b"old ac");
    assert_eq!(
        std::fs::read(&shared).unwrap(),
        b"old ac",
        "a shared symlink target is not replaced"
    );
    assert_eq!(
        std::fs::read(&old_ac).unwrap(),
        std::fs::read(current.join("ac")).unwrap()
    );
    assert!(
        std::fs::read_to_string(newest.join("previous-release"))
            .unwrap()
            .contains("old-b")
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let stop = calls
        .find("--user stop agent-company-workspace.service agent-company-watch@a.service")
        .unwrap();
    assert!(
        stop < calls
            .find("--user start agent-company-workspace.service")
            .unwrap()
    );
    std::fs::write(root.join("down"), "").unwrap();
    let script = std::fs::read_to_string(&fake).unwrap();
    std::fs::write(
        &fake,
        format!(
            r#"#!/bin/sh
case "$2" in
  list-units) printf 'agent-company-workspace.service\nagent-company-watch@a.service\n' ;;
  is-active)
    if [ "$4" = agent-company-workspace.service ]; then
      test ! -f "{0}/checked" || exit 3
    elif [ ! -f "{0}/checked" ]; then
      touch "{0}/checked"; exit 3
    fi ;;
esac
exit 0
"#,
            root.display()
        ),
    )
    .unwrap();
    let failed = upgrade("fedcba9876543210");
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("nothing was removed"));
    std::fs::write(
        &fake,
        script.replace("list-units) printf", "list-units) exit 0; printf"),
    )
    .unwrap();
    let retry = upgrade("fedcba9876543210");
    assert!(!retry.status.success());
    assert!(String::from_utf8_lossy(&retry.stderr).contains("agent-company-workspace.service"));
    assert_eq!(
        names("runtime/releases"),
        ["0123456789abcdef", "fedcba9876543210", "old-b"]
    );
    assert!(!upgrade("short").status.success());
    // A file diverged by an older upgrade (bare line still at the deleted
    // release) converges at the next upgrade, which owns both lines.
    std::fs::remove_file(root.join("down")).unwrap();
    let first_assets = store
        .join("runtime/releases/0123456789abcdef/workspace")
        .display()
        .to_string();
    let diverged = installed.replace("ASSETS=/old/workspace\n", "ASSETS=/gone/workspace\n");
    let diverged = diverged.replace(
        "AC_ASSETS=/old/workspace\n",
        &format!("AC_ASSETS={first_assets}\n"),
    );
    std::fs::write(&settings, &diverged).unwrap();
    let converged = upgrade("aabbccddeeff0011");
    assert!(
        converged.status.success(),
        "{}",
        String::from_utf8_lossy(&converged.stderr)
    );
    let converged_current = std::fs::read_link(store.join("runtime/current")).unwrap();
    assert!(!store.join("runtime/upgrade-units").exists());
    let healed = std::fs::read_to_string(&settings).unwrap();
    assert!(healed.contains(&format!(
        "\nASSETS={}",
        converged_current.join("workspace").display()
    )));
    assert!(healed.contains(&format!(
        "AC_ASSETS={}",
        converged_current.join("workspace").display()
    )));
}

#[path = "upgrade_make.rs"]
mod upgrade_make;
