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
    std::fs::write(&settings, "AC_STORE=x\nAC_ASSETS=/old\nAC_BIND=y\n").unwrap();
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
    assert_eq!(
        std::fs::read_to_string(&settings).unwrap(),
        format!(
            "AC_STORE=x\nAC_BIND=y\nAC_ASSETS={}\n",
            current.join("workspace").display()
        )
    );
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
}
