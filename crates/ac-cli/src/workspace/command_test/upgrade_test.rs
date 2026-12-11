use super::settings::sandbox::Sandbox;
use super::*;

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
    let installed = "# ac machine settings, written by `ac workspace init`; machine-local, never committed.\nMACHINE=host1\nTAILNET=tail1.ts.net\nCOMMANDER_LOGIN=op@example.com\nMAIN=host1\nSTORE=/store\nASSETS=/old/workspace\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:7378\nCLIS=codex\nACCOUNT=codex2\n# Derived from the values above; stored so the service can read them, recomputed by init --check.\nAC_ORIGIN=https://host1.tail1.ts.net\nAC_COMMANDER_LOGIN=op@example.com\nAC_OVERLORD_PAGE=https://host1.tail1.ts.net:7377\nAC_STORE=/store\nAC_ASSETS=/old/workspace\nAC_BIND=127.0.0.1:4817\nAC_OVERLORD=http://127.0.0.1:7378\nENDPOINT=https://host1.tail1.ts.net/agent-company\nPEER_ORIGIN=https://host1.tail1.ts.net:7377\nAC_REPOSITORY=keepme\n# keep me\n";
    std::fs::write(&settings, installed).unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(assets.join("_app")).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let log = root.join("systemctl.log");
    let fake = root.join("systemctl");
    std::fs::write(&fake, format!("#!/bin/sh\necho \"$*\" >> {log}\ncase \"$2\" in\n  list-units) printf 'agent-company-workspace.service loaded active running x\\nagent-company-watch@a.service loaded active running y\\n' ;;\n  is-active) [ \"$4\" = agent-company-watch@a.service ] && [ \"$(grep -c 'is-active --quiet agent-company-watch' {log})\" -lt 2 ] && exit 3; [ -e {down} ] && exit 3 ;;\nesac\nexit 0\n", log = log.display(), down = root.join("down").display())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = root.join("home");
    let overlord = root.join("overlord");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&overlord).unwrap();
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
            .env("PATH", &path)
            .env("HOME", &home)
            .env("OVERLORD_CONFIG_DIR", &overlord)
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
        .env("PATH", &path)
        .env("HOME", &home)
        .env("OVERLORD_CONFIG_DIR", &overlord)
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
        .env("PATH", &path)
        .env("HOME", &home)
        .env("OVERLORD_CONFIG_DIR", &overlord)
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
    let failed = upgrade("fedcba9876543210");
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("nothing was removed"));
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

fn real_snapshot() -> Vec<Option<Vec<u8>>> {
    let home = std::env::var("HOME").unwrap_or_default();
    [
        ".config/overlord/extensions/muse/extension.json",
        ".config/overlord/extensions/muse/observe.py",
        ".config/overlord/extensions.json",
        ".cargo/bin/ac",
        ".cache/agent-company/slots/state.json",
    ]
    .iter()
    .map(|rel| std::fs::read(std::path::Path::new(&home).join(rel)).ok())
    .collect()
}

#[test]
fn upgrade_syncs_muse_extension_at_revision_and_never_touches_the_real_home() {
    use std::os::unix::fs::MetadataExt;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let rev = super::settings::sandbox::git_repo(root);
    let repo = root.join("repo");
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let sandbox = Sandbox::open(root);
    let overlord = root.join("overlord");
    let installed = overlord.join("extensions/muse");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(
        overlord.join("extensions.json"),
        "{\"extensions\":{\"muse\":{\"enabled\":true}}}",
    )
    .unwrap();
    std::fs::write(installed.join("observe.py"), "old\n").unwrap();
    std::fs::write(installed.join("extension.json"), "{}").unwrap();
    std::fs::write(installed.join("custom.txt"), "keep\n").unwrap();
    let settings = root.join("workspace.env");
    std::fs::write(&settings, format!("MACHINE=host1\nTAILNET=tail1.ts.net\nSTORE={}\nASSETS=/old/workspace\nAC_REPOSITORY={}\n", store.display(), repo.display())).unwrap();
    let before = real_snapshot();
    let upgrade = || {
        sandbox
            .command()
            .env("AC_SYSTEMCTL", "/bin/true")
            .env("AC_UPGRADE_WAIT_SECONDS", "0")
            .args(["workspace", "upgrade"])
            .args([&store, &settings, &assets])
            .arg(&rev)
            .output()
            .unwrap()
    };
    let done = upgrade();
    let out = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(
        done.status.success(),
        "upgrade installs: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(
        out.contains("Synced extensions/muse"),
        "reports the sync: {out}"
    );
    assert_eq!(
        std::fs::read_to_string(installed.join("observe.py")).unwrap(),
        "#!/usr/bin/env python3\nnew\n"
    );
    assert_eq!(
        std::fs::read_to_string(installed.join("extension.json")).unwrap(),
        "{\"id\":\"muse\"}"
    );
    assert_eq!(
        std::fs::read_to_string(installed.join("custom.txt")).unwrap(),
        "keep\n"
    );
    assert_eq!(
        std::fs::read(sandbox.bin().join("ac")).unwrap(),
        std::fs::read(store.join("runtime/current/ac")).unwrap()
    );
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(installed.join("observe.py"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755
    );
    assert!(
        out.contains("/api/ext/reload"),
        "names the reload step: {out}"
    );
    let verdict: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(store.join("extension-sync.json")).unwrap())
            .unwrap();
    assert_eq!(verdict["revision"], rev);
    assert_eq!(verdict["result"], "changed");
    assert_eq!(verdict["reload_needed"], true);
    let json_ino = std::fs::metadata(installed.join("extension.json"))
        .unwrap()
        .ino();
    let again = upgrade();
    let out = String::from_utf8_lossy(&again.stdout).into_owned();
    assert!(out.contains("already in sync"), "skips the rewrite: {out}");
    assert_eq!(
        std::fs::metadata(installed.join("extension.json"))
            .unwrap()
            .ino(),
        json_ino
    );
    let verdict: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(store.join("extension-sync.json")).unwrap())
            .unwrap();
    assert_eq!(verdict["result"], "synced");
    let empty = root.join("overlord-empty");
    std::fs::create_dir_all(&empty).unwrap();
    let skipped = sandbox
        .command()
        .env("AC_SYSTEMCTL", "/bin/true")
        .env("AC_UPGRADE_WAIT_SECONDS", "0")
        .env("OVERLORD_CONFIG_DIR", &empty)
        .args(["workspace", "upgrade"])
        .args([&store, &settings, &assets])
        .arg(&rev)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&skipped.stdout).into_owned();
    assert!(
        out.contains("not registered"),
        "skips an unregistered machine: {out}"
    );
    assert!(!empty.join("extensions/muse").exists());
    assert_eq!(
        real_snapshot(),
        before,
        "real installation files are untouched"
    );
}

#[test]
fn upgrade_refuses_a_symlinked_install_directory_and_says_how_to_fix_it() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let rev = super::settings::sandbox::git_repo(root);
    let repo = root.join("repo");
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let sandbox = Sandbox::open(root);
    let overlord = root.join("overlord");
    std::fs::create_dir_all(overlord.join("extensions")).unwrap();
    let outside = root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("observe.py"), "outside\n").unwrap();
    std::os::unix::fs::symlink(&outside, overlord.join("extensions/muse")).unwrap();
    std::fs::write(
        overlord.join("extensions.json"),
        "{\"extensions\":{\"muse\":{\"enabled\":true}}}",
    )
    .unwrap();
    let settings = root.join("workspace.env");
    std::fs::write(&settings, format!("MACHINE=host1\nTAILNET=tail1.ts.net\nSTORE={}\nASSETS=/old/workspace\nAC_REPOSITORY={}\n", store.display(), repo.display())).unwrap();
    let done = sandbox
        .command()
        .env("AC_SYSTEMCTL", "/bin/true")
        .env("AC_UPGRADE_WAIT_SECONDS", "0")
        .args(["workspace", "upgrade"])
        .args([&store, &settings, &assets])
        .arg(&rev)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "a skipped extension still installs: {}",
        String::from_utf8_lossy(&done.stderr)
    );
    let out = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(
        out.contains("is a symlink") && out.contains("remove it"),
        "names the manual repair, not a retry: {out}"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("observe.py")).unwrap(),
        "outside\n"
    );
    let verdict: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(store.join("extension-sync.json")).unwrap())
            .unwrap();
    assert_eq!(verdict["result"], "failed");
}
