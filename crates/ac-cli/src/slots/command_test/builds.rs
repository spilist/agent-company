#![cfg(target_os = "linux")]
use super::Fixture;
use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn a_claim_removes_only_idle_unused_builds_outside_the_slots() {
    let fixture = Fixture::new();
    let home = fixture.root.path().join("home");
    let registry = home.join(".cache/agent-company/builds");
    fs::create_dir_all(&registry).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(48 * 60 * 60);
    let project = fixture.project();
    let build = |name: &str, package: &str| {
        let checkout = fixture.root.path().join(name);
        let profile = checkout.join("target/debug");
        let cache = profile.join("build").join(package);
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("output"), "built").unwrap();
        fs::write(profile.join(".cargo-lock"), "").unwrap();
        fs::write(checkout.join("uncommitted.txt"), "work").unwrap();
        for path in [cache.join("output"), cache, profile.join("build")] {
            fs::File::open(path).unwrap().set_modified(old).unwrap();
        }
        let record = format!("{}\n{}\n", profile.display(), checkout.display());
        fs::write(registry.join(name.replace('/', "-")), record).unwrap();
        profile
    };
    let idle = build("idle", "ac-cli");
    let primary = build("project/nested", "ac-cli");
    let slot = build("slots/9/tree", "ac-cli");
    let locked = build("locked", "ac-cli");
    let running = build("running", "ac-cli");
    let foreign = build("foreign", "other");
    let fresh = build("fresh", "ac-cli");
    fs::write(fresh.join("build/ac-cli/output"), "rebuilt").unwrap();
    // The main checkout with CARGO_TARGET_DIR outside it.
    let external = build("external", "ac-cli");
    let record = format!("{}\n{}\n", external.display(), project.display());
    fs::write(registry.join("external"), record).unwrap();
    let lock = fs::File::open(locked.join(".cargo-lock")).unwrap();
    lock.lock().unwrap();
    let mut process = Command::new("sleep")
        .arg("60")
        .current_dir(fixture.root.path().join("running"))
        .spawn()
        .unwrap();
    let claim = || {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "claim", project.to_str().unwrap(), "owner"])
            .env("HOME", &home)
            .env("AC_SLOTS", fixture.slots())
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    assert_eq!(claim()["idle_builds_removed"], 0);
    fs::create_dir_all(project.join("crates/ac-cli")).unwrap();
    fs::write(project.join("crates/ac-cli/build.rs"), "").unwrap();
    let claimed = claim();
    process.kill().unwrap();
    process.wait().unwrap();
    assert_eq!(claimed["idle_builds_removed"], 1);
    assert!(!idle.join("build").exists());
    assert!(fixture.root.path().join("idle/uncommitted.txt").exists());
    for kept in [locked, running, foreign, fresh, external, primary, slot] {
        assert!(kept.join("build").exists(), "{}", kept.display());
    }
}
