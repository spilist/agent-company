use super::*;

pub(super) fn installer(repo: &Path) {
    std::fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../install.sh"),
        repo.join("install.sh"),
    )
    .unwrap();
}

pub(super) fn fixture_link(file: &Path) {
    std::os::unix::fs::symlink(crate::process_support::fixture_binary(), file).unwrap();
}

#[test]
fn upgrade_requires_the_controller_and_a_matching_staged_revision() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let rev = "0123456789abcdef";
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    let settings = root.join("workspace.env");
    std::fs::write(&settings, "STORE=/store\n").unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let fake = root.join("systemctl");
    fixture_link(&fake);
    let units = root.join("units");
    std::fs::write(&units, "empty").unwrap();
    let upgrade = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .env("AC_SYSTEMCTL", &fake)
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root)
            .env_remove("PI_CODING_AGENT_DIR")
            .args(["workspace", "upgrade"])
            .args([&store, &settings, &assets])
            .arg(rev)
            .output()
            .unwrap()
    };
    let absent = upgrade();
    assert!(
        !absent.status.success(),
        "upgrade accepted an empty active unit list"
    );
    assert!(String::from_utf8_lossy(&absent.stderr).contains("agent-company-workspace.service"));
    assert!(!store.join("runtime/current").exists());
    std::fs::write(&units, "watcher").unwrap();
    assert!(!upgrade().status.success());
    assert!(!store.join("runtime/current").exists());
    std::fs::write(&units, "controller").unwrap();
    let damaged = store.join("runtime/releases").join(rev);
    std::fs::create_dir_all(&damaged).unwrap();
    std::fs::write(damaged.join("ac"), "fixture").unwrap();
    std::fs::write(damaged.join("revision"), "wrong").unwrap();
    assert!(!upgrade().status.success());
    assert!(!store.join("runtime/current").exists());
    assert!(!store.join("backups").exists());
    std::fs::remove_dir_all(damaged).unwrap();
    let done = upgrade();
    let out = String::from_utf8_lossy(&done.stdout);
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(
        out.contains("Backup at ") && !out.contains("Installed "),
        "{out}"
    );
    assert!(
        !std::fs::read_to_string(&settings)
            .unwrap()
            .contains("AC_REPOSITORY"),
        "the checkout an upgrade ran from is never saved as the repository"
    );
}

#[test]
fn upgrade_backs_up_what_changes_switches_the_release_and_keeps_two_releases_and_three_backups() {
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
    let email = ["op", "example.com"].join("@");
    let tailnet = ["tail1", "ts.net"].join(".");
    let installed = format!(
        "# ac machine settings, written by `ac workspace init`; machine-local, never committed.\nMACHINE=host1\nTAILNET={tailnet}\nCOMMANDER_LOGIN={email}\nMAIN=host1\nSTORE=/store\nASSETS=/old/workspace\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:9\n# Derived from the values above; stored so the service can read them, recomputed by init --check.\nAC_ORIGIN=https://host1.{tailnet}\nAC_COMMANDER_LOGIN={email}\nAC_OVERLORD_PAGE=https://host1.{tailnet}:7377\nAC_STORE=/store\nAC_ASSETS=/old/workspace\nAC_BIND=127.0.0.1:4817\nAC_OVERLORD=http://127.0.0.1:9\nENDPOINT=https://host1.{tailnet}/agent-company\nAC_REPOSITORY=keepme\n# keep me\n"
    );
    std::fs::write(&settings, &installed).unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(assets.join("_app")).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let log = root.join("systemctl.log");
    let fake = root.join("systemctl");
    fixture_link(&fake);
    let units = root.join("units");
    std::fs::write(&units, "both").unwrap();
    let bin = root.join("bin");
    std::fs::create_dir(&bin).unwrap();
    let old_ac = bin.join("ac");
    let shared = root.join("shared-ac");
    crate::fixture::executable::script(&shared, "old ac");
    std::os::unix::fs::symlink(&shared, &old_ac).unwrap();
    let home = root.join("home");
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
            .env("HOME", &home)
            .env_remove("PI_CODING_AGENT_DIR")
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
    assert!(
        !home.exists(),
        "a machine without managed Pi files is left alone"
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
    std::fs::write(&units, "alternating").unwrap();
    let failed = upgrade("fedcba9876543210");
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("nothing was removed"));
    std::fs::write(&units, "empty").unwrap();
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
    std::fs::write(&units, "both").unwrap();
    let rerun = upgrade("fedcba9876543210");
    assert!(
        rerun.status.success(),
        "{}",
        String::from_utf8_lossy(&rerun.stderr)
    );
    assert_eq!(
        names("runtime/releases"),
        ["0123456789abcdef", "fedcba9876543210"]
    );
    let rerun_backup = store.join("backups").join(
        names("backups")
            .iter()
            .rfind(|n| n.ends_with("-before-fedcba987654"))
            .unwrap(),
    );
    assert!(
        std::fs::read_to_string(rerun_backup.join("previous-release"))
            .unwrap()
            .contains("0123456789abcdef")
    );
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
    let pi = home.join(".pi/agent");
    let edited = pi.join("extensions/ac-policy.ts");
    std::fs::create_dir_all(edited.parent().unwrap()).unwrap();
    std::fs::write(pi.join(".ac-pi-manifest.json"), "{}").unwrap();
    std::fs::write(&edited, "mine").unwrap();
    let converged = upgrade("aabbccddeeff0011");
    assert!(
        converged.status.success(),
        "{}",
        String::from_utf8_lossy(&converged.stderr)
    );
    assert!(String::from_utf8_lossy(&converged.stderr).contains("Refused modified Pi file"));
    assert_eq!(std::fs::read(&edited).unwrap(), b"mine");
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
    std::fs::remove_file(&edited).unwrap();
    let held = std::fs::File::create(pi.join(".ac-pi-install.lock")).unwrap();
    held.lock().unwrap();
    let busy = upgrade("ccddeeff00112233");
    assert!(
        busy.status.success(),
        "{}",
        String::from_utf8_lossy(&busy.stderr)
    );
    assert!(String::from_utf8_lossy(&busy.stderr).contains("install lock is not free"));
    assert!(!edited.exists());
    drop(held);
    let refreshed = upgrade("bbccddeeff001122");
    assert!(
        refreshed.status.success(),
        "{}",
        String::from_utf8_lossy(&refreshed.stderr)
    );
    assert!(String::from_utf8_lossy(&refreshed.stdout).contains("Pi files refreshed"));
    assert!(edited.is_file());
}

#[path = "upgrade_build.rs"]
pub(crate) mod upgrade_build;
