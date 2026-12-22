use super::discovery::pickup_with;
use super::*;
use std::fs;

const PI: &str = "go:a32cbbb15464f731c6c2";
const OPEN_CODE: &str = "go:1a40d318853e04e906f7";

#[test]
#[ignore = "run cargo xtask worker-observers to build the vendored daemon"]
fn distinct_go_profiles_reach_the_seat_selector() {
    pickup_with("opencode", true, |w, stand| {
        let root = w.directory.path();
        fs::create_dir_all(root.join(".pi/agent")).unwrap();
        fs::write(
            root.join(".pi/agent/auth.json"),
            r#"{"opencode-go":{"key":"pi-fixture"}}"#,
        )
        .unwrap();
        // Confirm the legacy collector, then migrate while a conflicting old file remains.
        collect(root, 0, "10");
        let dir = root.join(".local/share/opencode");
        fs::write(
            dir.join("auth.json"),
            r#"{"opencode-go":{"key":"pi-fixture"}}"#,
        )
        .unwrap();
        let db = rusqlite::Connection::open(dir.join("opencode.db")).unwrap();
        db.execute_batch(
            r#"DROP TABLE IF EXISTS credential;
            CREATE TABLE credential(integration_id TEXT, active INTEGER, value TEXT);
            INSERT INTO credential VALUES
                ('opencode-go',0,'{"type":"key","key":"inactive"}'),
                ('opencode-go',1,'{"type":"key","key":"account-private"}');"#,
        )
        .unwrap();
        let exhausted = collect(root, 0, "100");
        assert_eq!(exhausted["accounts"][0]["windows"][0]["remaining"], 100.0);
        // The free route starts whatever the Go reading; only OpenCode's own positive reading
        // enables Go, so the Pi account's balance is never borrowed.
        let free = || json!(["opencode"]);
        stand.quotas(exhausted);
        assert_eq!(route(w), free());
        fs::remove_file(dir.join("auth.json")).unwrap();
        let positive = collect(root, 100, "15");
        assert!(!positive.to_string().contains("account-private"));
        assert_eq!(positive["accounts"][1]["windows"][0]["remaining"], 85.0);
        stand.quotas(positive.clone());
        assert_eq!(route(w), json!(["opencode", "opencode-go"]));
        let incomplete = collect(root, 100, "partial");
        stand.quotas(incomplete.clone());
        assert_eq!(route(w), free());
        assert!(incomplete["accounts"][1]["error"].is_string());
        // A previously installed daemon could still have published partial windows.
        let mut old = positive.clone();
        old["accounts"][1]["windows"].as_array_mut().unwrap().pop();
        stand.quotas(old);
        assert_eq!(route(w), free());
        let failed = collect(root, 0, "fail");
        assert_eq!(
            failed["accounts"][1]["windows"],
            positive["accounts"][1]["windows"]
        );
        assert!(failed["accounts"][1]["error"].is_string());
        stand.quotas(failed);
        assert_eq!(route(w), free());
        // Without one active Go login nothing binds OpenCode, whatever the readings say.
        db.execute_batch("UPDATE credential SET active=0").unwrap();
        stand.quotas(positive);
        refused(w, "0 exhausted");
        db.execute_batch("UPDATE credential SET active=1 WHERE value LIKE '%account-private%'")
            .unwrap();
        stand.quotas(collect(root, 100, "15"));
    });
}

fn collect(root: &Path, pi: u8, oc: &str) -> Value {
    let curl = root.join("bin/curl");
    fs::write(
        &curl,
        format!(
            r#"#!/bin/sh
while read line; do
    case "$line" in
        *pi-fixture*) used={pi} ;;
        *account-private*) used={oc} ;;
    esac
done
[ "$used" != fail ] || exit 1
if [ "$used" = partial ]; then
    echo '{{"usage":{{"rolling":{{"percent":15}}}}}}'
    exit 0
fi
printf '{{"usage":{{"rolling":{{"percent":%s}},"weekly":{{"percent":1}},"monthly":{{"percent":0}}}}}}' "$used"
"#
        ),
    )
    .unwrap();
    fs::set_permissions(curl, PermissionsExt::from_mode(0o755)).unwrap();
    let result = refresh(root);
    let accounts = result["accounts"].as_array().unwrap();
    assert_eq!(
        accounts
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [PI, OPEN_CODE]
    );
    result
}

/// Selects with the installation's pair and returns the providers the start would enable, as the
/// model check before the slot recorded them; the probe task has no checkout, so nothing starts.
fn route(w: &Workspace) -> Value {
    let root = w.directory.path();
    let config = root.join("model-config");
    let _ = fs::remove_file(&config);
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "%1"])
        .env_clear()
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        )
        .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
        .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root)
        .env("PATH", root.join("bin"))
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("no checkout"), "{error}");
    let config: Value = serde_json::from_slice(&fs::read(config).unwrap()).unwrap();
    config["enabled_providers"].clone()
}

fn refused(w: &Workspace, reason: &str) {
    let root = w.directory.path();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "start"])
        .arg(&w.store)
        .arg(&w.endpoint)
        .arg(w.credential(STARTER))
        .args(["probe", TASK, "%1"])
        .env_clear()
        .env(
            "AC_OVERLORD",
            fs::read_to_string(root.join("overlord")).unwrap(),
        )
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root)
        .env("PATH", root.join("bin"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains(reason), "{error}");
}

#[path = "service_path.rs"]
mod service_path;

fn refresh(root: &Path) -> Value {
    refresh_with_path(root, &root.join("bin"))
}

fn refresh_with_path(root: &Path, path: &Path) -> Value {
    let cache = root.join(".overlord/quotas.json");
    if cache.exists() {
        let mut old: Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
        old["updated_at"] = json!(0);
        fs::write(&cache, old.to_string()).unwrap();
    }
    let mut daemon = Command::new(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/overlord/target/debug/overlord"),
    )
    .env_clear()
    .env("HOME", root)
    .env("PATH", path)
    .env("OVERLORD_TMUX", "/usr/bin/false")
    .args(["daemon", "--listen", "127.0.0.1:0", "--name", "fixture"])
    .spawn()
    .unwrap();
    let snapshot = (0..200).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(25));
        let value: Value = serde_json::from_slice(&fs::read(&cache).ok()?).ok()?;
        (value["updated_at"].as_u64()? > 0).then_some(value)
    });
    let _ = daemon.kill();
    daemon.wait().unwrap();
    snapshot.expect("collector did not publish a fresh cache")
}

#[test]
#[ignore = "run cargo xtask worker-observers to build the vendored daemon"]
fn muse_refresh_is_bound_to_the_login_across_failure_and_restart() {
    pickup_with("muse", true, |w, stand| {
        let root = w.directory.path();
        let cli = root.join("bin/muse");
        let good = fs::read_to_string(&cli).unwrap();
        let first = refresh(root);
        let account = &first["accounts"][0];
        assert_eq!(account["id"], "muse:ffbc2dfc402782325da7");
        assert_eq!(account["windows"][1]["remaining"], 1.0);
        let agent =
            json!({"id":"muse","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]});
        stand.quotas(first.clone());
        stand.extensions(vec![agent.clone()]);
        refused(w, "0 exhausted");
        stand.extensions(vec![agent, json!({"id":"muse-quota","kind":"quota","builtin":true,"enabled":true,"missing_requires":[]})]);
        let mut partial = first.clone();
        partial["accounts"][0]["windows"]
            .as_array_mut()
            .unwrap()
            .pop();
        stand.quotas(partial);
        refused(w, "0 exhausted");
        let mut duplicate = first.clone();
        duplicate["accounts"][0]["windows"][1]["label"] = json!("window");
        stand.quotas(duplicate);
        refused(w, "0 exhausted");
        fs::remove_file(&cli).unwrap();
        crate::fixture::executable::install("/usr/bin/false", &cli);
        let failed = refresh(root);
        assert_eq!(failed["accounts"][0]["windows"], account["windows"]);
        assert!(failed["accounts"][0]["error"].is_string());
        stand.quotas(failed);
        refused(w, "0 exhausted");
        let profile = root.join(".config/muse/auth.json");
        let original = fs::read(&profile).unwrap();
        fs::write(
            &cli,
            good.replace(
                "echo probe",
                "echo '{}' > \"$HOME/.config/muse/auth.json\"\necho probe",
            ),
        )
        .unwrap();
        let changed = refresh(root);
        assert!(changed["accounts"][0]["error"].is_string());
        stand.quotas(first);
        refused(w, "0 exhausted");
        fs::write(profile, original).unwrap();
        fs::write(&cli, good).unwrap();
        let recovered = refresh(root);
        assert!(recovered["accounts"][0]["error"].is_null());
        stand.quotas(recovered);
        fs::remove_file(root.join("checks")).unwrap();
    });
}
