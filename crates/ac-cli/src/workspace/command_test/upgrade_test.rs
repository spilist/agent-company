use super::*;
use ac_agents::file_lock::FileLock;
use std::{fs, os::unix::fs::MetadataExt};

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn upgrade_cmd(store: &Path, settings: &Path, assets: &Path, revision: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ac"));
    cmd.env_remove("PI_CODING_AGENT_DIR")
        .args(["workspace", "upgrade"])
        .args([store, settings, assets])
        .arg(revision);
    cmd
}

#[rustfmt::skip]
fn succeeded(out: &std::process::Output) -> String {
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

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
    std::fs::write(&settings, "STORE=/store\nAC_NO_TERMINALS=1\n").unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let fake = root.join("systemctl");
    fixture_link(&fake);
    let units = root.join("units");
    std::fs::write(&units, "empty").unwrap();
    let upgrade = || {
        let mut cmd = upgrade_cmd(&store, &settings, &assets, rev);
        cmd.env("AC_SYSTEMCTL", &fake)
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root)
            .output()
            .unwrap()
    };
    let absent = upgrade();
    #[rustfmt::skip]
    assert!(!absent.status.success(), "upgrade accepted an empty active unit list");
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
    let out = succeeded(&upgrade());
    #[rustfmt::skip]
    assert!(out.contains("Backup at ") && !out.contains("Installed "), "{out}");
    #[rustfmt::skip]
    assert!(!read(&settings).contains("AC_REPOSITORY"), "the checkout an upgrade ran from is never saved as the repository");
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
    let active = store.join("runtime/current");
    std::os::unix::fs::symlink(store.join("runtime/releases/old-b"), &active).unwrap();
    let settings = root.join("workspace.env");
    let email = ["op", "example.com"].join("@");
    let tailnet = ["tail1", "ts.net"].join(".");
    let installed = format!(
        "# ac machine settings, written by `ac workspace init`; machine-local, never committed.\nMACHINE=host1\nTAILNET={tailnet}\nCOMMANDER_LOGIN={email}\nMAIN=host1\nSTORE=/store\nASSETS=/old/workspace\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:9\n# Derived from the values above; stored so the service can read them, recomputed by init --check.\nAC_ORIGIN=https://host1.{tailnet}\nAC_COMMANDER_LOGIN={email}\nAC_OVERLORD_PAGE=https://host1.{tailnet}:7377\nAC_STORE=/store\nAC_ASSETS=/old/workspace\nAC_BIND=127.0.0.1:4817\nAC_OVERLORD=http://127.0.0.1:9\nENDPOINT=https://host1.{tailnet}/agent-company\nAC_NO_TERMINALS=1\nAC_REPOSITORY=keepme\n# keep me\n"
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
        active.as_path(),
        &bin,
        Path::new("/usr/bin"),
        Path::new("/bin"),
    ])
    .unwrap();
    let upgrade = |revision: &str| {
        let mut cmd = upgrade_cmd(&store, &settings, &assets, revision);
        cmd.env("AC_SYSTEMCTL", &fake)
            .env("OVERLORD_CONFIG_DIR", root.join("overlord"))
            .env("PATH", &path)
            .env("HOME", &home)
            .env("AC_UPGRADE_WAIT_SECONDS", "4")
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
    let first = "0123456789abcdef";
    let second = "fedcba9876543210";
    succeeded(&upgrade(first));
    #[rustfmt::skip]
    assert!(!home.exists(), "a machine without managed Pi files is left alone");
    assert_eq!(names("runtime/releases"), [first, "old-b"]);
    let current = fs::read_link(&active).unwrap();
    assert!(current.ends_with(first));
    assert!(current.join("ac").is_file() && current.join("workspace/index.html").is_file());
    let source = read(current.join("overlord-source"));
    assert!(source.trim().len() == 64 && source.trim().bytes().all(|b| b.is_ascii_hexdigit()));
    let first_assets = current.join("workspace").display().to_string();
    let upgraded = installed.replace("/old/workspace", &first_assets);
    assert_eq!(read(&settings), upgraded);
    // A real init after the upgrade must not resurrect the old release: the
    // two asset lines stay at the new release path and unknown lines stay.
    let init = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "init"])
        .arg(&settings)
        .args(["--tailnet", "tail2.ts.net"])
        .output()
        .unwrap();
    let init_out = succeeded(&init);
    assert!(init_out.contains(&format!("restore: cp {}.bak", settings.display())));
    assert_eq!(read(format!("{}.bak", settings.display())), upgraded);
    let after_init = read(&settings);
    assert!(after_init.contains(&format!("\nASSETS={first_assets}\n")));
    assert!(after_init.contains(&format!("\nAC_ASSETS={first_assets}\n")));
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
    #[rustfmt::skip]
    assert!(!check_out.contains("MISMATCH AC_ASSETS"), "init keeps the new release: {check_out}");
    assert!(current.join("workspace").is_dir());
    let backups = names("backups");
    assert_eq!(backups.len(), 4, "{backups:?}");
    assert!(backups.contains(&"before-something-else".to_string()));
    assert!(!backups.contains(&"0000000000-before-aaaaaaaaaaaa".to_string()));
    let backup = |revision: &str| {
        let suffix = format!("-before-{}", &revision[..12]);
        let all = names("backups");
        store
            .join("backups")
            .join(all.iter().rfind(|n| n.ends_with(&suffix)).unwrap())
    };
    let newest = backup(first);
    assert_eq!(read(newest.join("store/journal.sqlite3")), "journal");
    assert_eq!(read(newest.join("store/credentials/a.key")), "secret");
    assert!(!newest.join("store/evidence").exists() && !newest.join("store/runtime").exists());
    assert_eq!(std::fs::read(newest.join("path-ac")).unwrap(), b"old ac");
    #[rustfmt::skip]
    assert_eq!(std::fs::read(&shared).unwrap(), b"old ac", "a shared symlink target is not replaced");
    #[rustfmt::skip]
    assert_eq!(std::fs::read(&old_ac).unwrap(), std::fs::read(current.join("ac")).unwrap());
    assert!(read(newest.join("previous-release")).contains("old-b"));
    let calls = read(&log);
    let stop = calls
        .find("--user stop agent-company-workspace.service agent-company-watch@a.service")
        .unwrap();
    #[rustfmt::skip]
    assert!(stop < calls.find("--user start agent-company-workspace.service").unwrap());
    std::fs::write(root.join("down"), "").unwrap();
    std::fs::write(&units, "alternating").unwrap();
    let original = fs::File::open(current.join("ac")).unwrap();
    let failed = upgrade(second);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("nothing was removed"));
    std::fs::write(&units, "empty").unwrap();
    let retry = upgrade(second);
    assert!(!retry.status.success());
    assert!(String::from_utf8_lossy(&retry.stderr).contains("agent-company-workspace.service"));
    assert_eq!(names("runtime/releases"), [first, second, "old-b"]);
    assert!(!upgrade("short").status.success());
    let reused = store.join(format!("runtime/releases/{second}/overlord-source"));
    std::fs::write(&reused, "kept\n").unwrap();
    std::fs::remove_file(root.join("down")).unwrap();
    std::fs::write(&units, "both").unwrap();
    succeeded(&upgrade(second));
    assert_eq!(read(&reused), "kept\n");
    assert_eq!(names("runtime/releases"), [first, second]);
    assert!(read(backup(second).join("previous-release")).contains(first));
    assert!(fs::read_link(&active).unwrap().ends_with(second));
    succeeded(&upgrade(first));
    assert_eq!(fs::read_link(&active).unwrap(), current);
    assert_eq!(
        fs::metadata(active.join("ac")).unwrap().ino(),
        original.metadata().unwrap().ino()
    );
    assert_eq!(read(active.join("overlord-source")), source);
    let diverged = upgraded.replace(
        &format!("\nASSETS={first_assets}\n"),
        "\nASSETS=/gone/workspace\n",
    );
    std::fs::write(&settings, &diverged).unwrap();
    let pi = home.join(".pi/agent");
    let edited = pi.join("extensions/ac-policy.ts");
    std::fs::create_dir_all(edited.parent().unwrap()).unwrap();
    std::fs::write(pi.join(".ac-pi-manifest.json"), "{}").unwrap();
    std::fs::write(&edited, "mine").unwrap();
    let converged = upgrade("aabbccddeeff0011");
    succeeded(&converged);
    assert!(String::from_utf8_lossy(&converged.stderr).contains("Refused modified Pi file"));
    assert_eq!(std::fs::read(&edited).unwrap(), b"mine");
    let workspace = fs::read_link(&active).unwrap().join("workspace");
    assert!(!store.join("runtime/upgrade-units").exists());
    assert!(!store.join("runtime/upgrade-pending").exists());
    let healed = read(&settings);
    assert!(healed.contains(&format!("\nASSETS={}", workspace.display())));
    assert!(healed.contains(&format!("\nAC_ASSETS={}", workspace.display())));
    std::fs::remove_file(&edited).unwrap();
    let held = std::fs::File::create(pi.join(".ac-pi-install.lock")).unwrap();
    let held = FileLock::wait(held).unwrap();
    let busy = upgrade("ccddeeff00112233");
    succeeded(&busy);
    assert!(String::from_utf8_lossy(&busy.stderr).contains("install lock is not free"));
    assert!(!edited.exists());
    drop(held);
    let refreshed_out = succeeded(&upgrade("bbccddeeff001122"));
    assert!(refreshed_out.contains("Pi files refreshed"));
    assert!(edited.is_file());
}

#[path = "upgrade_build.rs"]
pub(crate) mod upgrade_build;

#[test]
fn terminal_enabled_upgrade_needs_the_current_endpoint_and_canonical_contract_before_cleanup() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    std::fs::create_dir_all(store.join("runtime/releases/old")).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    let home = root.join("home");
    std::fs::create_dir_all(home.join(".config/overlord")).unwrap();
    std::fs::write(
        home.join(".config/overlord/hosts.env"),
        "OVERLORD_BOARD='https://host1.tail.test/agent-company/'\nOVERLORD_HOSTS='host1'\nOVERLORD_PORT='7377'\nOVERLORD_BOARD_OVERLORD_ORIGIN='https://host1.tail.test:7377'\n",
    )
    .unwrap();
    let settings = root.join("workspace.env");
    std::fs::write(
        &settings,
        "MACHINE=host1\nTAILNET=tail.test\nMAIN=host1\nCOMMANDER_LOGIN=a@x\nSTORE=/store\nASSETS=/old\nBIND=127.0.0.1:4817\nOVERLORD=http://127.0.0.1:9\nAC_OVERLORD_PAGE=https://host1.tail.test:7377\nAC_BOARD_OVERLORD_PAGE=https://host1.tail.test:7377\nAC_OVERLORD=http://127.0.0.1:9\nENDPOINT=https://host1.tail.test/agent-company\n",
    )
    .unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let fake = root.join("systemctl");
    fixture_link(&fake);
    std::fs::write(root.join("units"), "controller").unwrap();
    let revision = "0123456789abcdef";
    let upgrade = |endpoint: Option<&str>| {
        let mut command = upgrade_cmd(&store, &settings, &assets, revision);
        command
            .env_remove("AC_OVERLORD_CONFIG")
            .env("AC_SYSTEMCTL", &fake)
            .env("PATH", &home)
            .env("HOME", &home)
            .env("AC_UPGRADE_WAIT_SECONDS", "0");
        if let Some(endpoint) = endpoint {
            command.env("AC_UPGRADE_ENDPOINT", endpoint);
        } else {
            command.env_remove("AC_UPGRADE_ENDPOINT");
        }
        command.output().unwrap()
    };
    let no_endpoint = upgrade(None);
    assert!(!no_endpoint.status.success());
    assert!(String::from_utf8_lossy(&no_endpoint.stderr).contains("current ENDPOINT"));
    assert!(!store.join("runtime/current").exists());
    let endpoint = Some("https://host1.tail.test/agent-company");
    let missing = upgrade(endpoint);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("AC_TERMINAL_HOSTS"));
    let hosts = format!("{}AC_TERMINAL_HOSTS=host1\n", read(&settings));
    fs::write(&settings, &hosts).unwrap();
    let no_origin = upgrade(endpoint);
    assert!(!no_origin.status.success());
    assert!(String::from_utf8_lossy(&no_origin.stderr).contains("AC_ORIGIN"));
    let canonical = format!("{hosts}AC_ORIGIN=https://host1.tail.test\n");
    for key in ["AC_OVERLORD_PAGE", "AC_BOARD_OVERLORD_PAGE"] {
        let page = format!("{key}=https://host1.tail.test:7377");
        fs::write(&settings, canonical.replace(&page, &format!("{page}/"))).unwrap();
        let invalid = upgrade(endpoint);
        assert!(!invalid.status.success());
        let error = String::from_utf8_lossy(&invalid.stderr);
        assert!(error.contains(key), "{key}: {error}");
    }
    assert!(!read(root.join("systemctl.log")).contains("--user stop "));
    assert!(!store.join("runtime/current").exists());
    assert!(!store.join("backups").exists());
    assert!(store.join("runtime/releases/old").is_dir());
    assert!(store.join("runtime/upgrade-units").is_file());
    assert!(store.join("runtime/upgrade-pending").is_file());

    fs::write(&settings, canonical).unwrap();
    let backups = store.join("backups");
    for index in 0..3 {
        fs::create_dir_all(backups.join(format!("000000000{index}-before-aaaaaaaaaaaa"))).unwrap();
    }
    fs::write(root.join("disable-on-restart"), "").unwrap();
    let changed = upgrade(endpoint);
    assert!(!changed.status.success());
    let error = String::from_utf8_lossy(&changed.stderr);
    assert!(
        error.contains("Terminal configuration changed during upgrade"),
        "{error}"
    );
    assert!(read(root.join("systemctl.log")).contains("--user start "));
    assert_eq!(
        read(store.join("runtime/current/revision")).trim(),
        revision
    );
    assert_eq!(fs::read_dir(backups).unwrap().count(), 4);
    assert!(store.join("runtime/releases/old").is_dir());
    assert!(store.join("runtime/upgrade-units").is_file());
    assert!(store.join("runtime/upgrade-pending").is_file());
}

#[test]
fn an_outer_install_pending_marker_stays_until_install_cleanup() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let store = root.join("store");
    std::fs::create_dir_all(store.join("runtime")).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    let settings = root.join("workspace.env");
    std::fs::write(&settings, "STORE=/store\nAC_NO_TERMINALS=1\n").unwrap();
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(assets.join("index.html"), "page").unwrap();
    let fake = root.join("systemctl");
    fixture_link(&fake);
    std::fs::write(root.join("units"), "controller").unwrap();
    let revision = "0123456789abcdef";
    let pending = store.join("runtime/upgrade-pending");
    std::fs::write(&pending, format!("2026-12-30T00:00:00Z {revision}\n")).unwrap();
    let output = upgrade_cmd(&store, &settings, &assets, revision)
        .env("AC_SYSTEMCTL", &fake)
        .env("AC_UPGRADE_MARKER_EXTERNAL", "1")
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("AC_UPGRADE_WAIT_SECONDS", "0")
        .output()
        .unwrap();
    succeeded(&output);
    assert!(pending.is_file());
    assert_eq!(
        std::fs::read_to_string(&pending).unwrap(),
        format!("2026-12-30T00:00:00Z {revision}\n")
    );
}
