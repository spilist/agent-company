use super::*;
use sha2::{Digest, Sha256};
use std::{io::Write, process::Stdio};

#[test]
fn a_refused_pi_entry_records_status_and_releases_its_window_and_slot() {
    let (w, stand, root) = fixture();
    super::worker_roots_test::project(&w, &root);
    let bin = root.join("bin");
    let pi_path = bin.join("pi");
    let install_pi = || crate::fixture::executable::script(&pi_path, AGENT);
    install_pi();

    let mut path = bin.as_os_str().to_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap());
    let installed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "install-pi"])
        .env("HOME", &root)
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let import_key = || {
        let mut vault = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["vault", "import", "ac", "worker-codex"])
            .env("HOME", &root)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        vault
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"OPENGATEWAY_API_KEY=fixture-opengateway-value\n")
            .unwrap();
        assert!(vault.wait().unwrap().success());
    };
    import_key();
    let account: String = Sha256::digest(b"worker-codex")
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let agents = root.join(".config/agent-company");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join("worker-agents.json"),
        json!([{"agent":"pi","account":format!("opengateway:{}", &account[..20]),"enabled":true}])
            .to_string(),
    )
    .unwrap();

    let slot = |number: u8| {
        let tree = root.join(format!("slots/{number}/tree"));
        let files = tree.join(".worker/.ac");
        let facts = json!({"session_id":null,"pid":77,"started":5,"cwd":tree});
        (files, pane("%5", "shell", "thread-9", "running", facts))
    };
    let (files, shell) = slot(1);
    let settings = root.join(".pi/agent/settings.json");
    std::fs::write(&settings, br#"{"showHardwareCursor":false}"#).unwrap();
    stand.extensions(vec![
        json!({"id":"pi","kind":"agent","builtin":true,"enabled":true,"missing_requires":[]}),
    ]);
    until("local survey", || {
        w.store.join("worker-local.json").exists().then_some(())
    });
    let at = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let survey = json!({"host":"host-a","checked_at":at,"agents":{"pi":{
        "profile":"recognized","observer":true,"configured":true,"quota":null,
        "credits":{"observed_at":at,"error":null,"snapshot":{
            "currency":"USD","balance_micros":1000000,"credit_limit_micros":0,
            "available_balance_micros":1000000,"model_credits":[],
            "key_status":"active","suspension_reason":null,"spending_limit":null
        }}
    }}});
    std::fs::write(w.store.join("worker-local.json"), json!([survey, []]).to_string()).unwrap();

    let start = |name: &str, shell: &Value| {
        stand.set(vec![shell.clone()]);
        let started = begin(&w, name, "pi", "%1").output().unwrap();
        assert!(started.status.success(), "{}", String::from_utf8_lossy(&started.stderr));
    };
    let refuses = |mut enter: Command, files: &Path, reason: &str| {
        let output = enter.output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains(reason), "{said}");
        let status = std::fs::read_to_string(files.join("status")).unwrap();
        assert!(status.starts_with("not started: ") && status.contains(reason), "{status}");
        assert!(!files.join("entered").exists());
    };
    let enter = |name: &str| worker(&w, "%5", &["enter", name]);
    let passes = |name: &str| {
        let output = super::worker_roots_test::pass_at(&w, name, &root.join("slots"));
        super::super::worker_helpers::pass_standing(output)
    };
    let releases = |name: &str, files: &Path, shell: &Value| {
        stand.set(vec![shell.clone()]);
        let before = stand.posts(200).len();
        assert_eq!(passes(name), "ended");
        let close = [json!({"pane":"%5","key":"C-b"}), json!({"pane":"%5","text":"x"})];
        assert_eq!(stand.posts(200)[before..], close);
        stand.set(vec![]);
        assert_eq!(passes(name), "released");
        assert!(!files.exists());
    };

    start("w5", &shell);
    refuses(enter("w5"), &files, "showHardwareCursor=false");
    refuses(enter("w5"), &files, "showHardwareCursor=false");
    releases("w5", &files, &shell);
    std::fs::remove_file(&settings).unwrap();

    start("w6", &shell);
    let delete_pi = bin.join("pi.delete");
    std::fs::write(&delete_pi, "").unwrap();
    refuses(enter("w6"), &files, "No such file");
    releases("w6", &files, &shell);
    std::fs::remove_file(delete_pi).unwrap();
    install_pi();

    start("w7", &shell);
    let removed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["vault", "delete", "ac", "worker-codex"])
        .env("HOME", &root)
        .output()
        .unwrap();
    assert!(removed.status.success(), "{}", String::from_utf8_lossy(&removed.stderr));
    refuses(enter("w7"), &files, "Missing OPENGATEWAY_API_KEY");
    releases("w7", &files, &shell);
    import_key();

    start("w8", &shell);
    let mut handoff = enter("w8");
    handoff.env("TMPDIR", &pi_path);
    refuses(handoff, &files, "Not a directory");
    let pi_wait = bin.join("pi.wait");
    let switch = |key: &str, skip: &[&str], expected: u64| {
        w.apply(key, "commander", json!({"operation":"seat_loop","enabled":false,"skip":skip,"reason":"Changed during setup","expected":expected}));
    };
    std::fs::write(bin.join("pi.setup"), b"").unwrap();
    let entering = enter("w8").stderr(Stdio::piped()).spawn().unwrap();
    until("the Pi setup", || pi_wait.exists().then_some(()));
    switch("skip-pi", &["pi"], 0);
    std::fs::remove_file(&pi_wait).unwrap();
    let skipped = entering.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&skipped.stderr);
    assert_eq!(skipped.status.code(), Some(2), "{said}");
    assert!(said.contains("pi is skipped on this machine in Settings"), "{said}");
    assert!(!files.join("agent").exists());
    switch("use-pi", &[], 1);
    std::fs::write(&pi_wait, b"").unwrap();
    let entered = enter("w8")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    until("the retried Pi entry", || {
        files.join("entered").exists().then_some(())
    });
    assert!(!files.join("status").exists());
    assert!(!files.join("exit").exists());
    std::fs::remove_file(pi_wait).unwrap();
    let entered = entered.wait_with_output().unwrap();
    assert!(
        entered.status.success(),
        "{}",
        String::from_utf8_lossy(&entered.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(files.join("status")).unwrap(),
        "0"
    );

    let (files, shell) = slot(2);
    start("w9", &shell);
    std::fs::create_dir(files.join("agent")).unwrap();
    refuses(enter("w9"), &files, "Is a directory");
    releases("w9", &files, &shell);
}
