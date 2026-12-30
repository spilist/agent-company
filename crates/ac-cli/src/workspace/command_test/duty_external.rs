use super::*;

fn fixture_executable(path: &std::path::Path, source: &str) {
    let source_path = path.with_extension("rs");
    std::fs::write(&source_path, source).unwrap();
    let status = Command::new("rustc")
        .arg("--edition=2024")
        .arg(&source_path)
        .arg("-o")
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn an_external_check_reports_changes_once_across_restart_and_unknown() {
    let mut w = Workspace::new();
    let probe = Probe::new(&w, None);
    main(&w);
    let words = w.directory.path().join("external-words");
    let script = w.directory.path().join("external-check");
    fixture_executable(
        &script,
        r#"
fn main() {
    let dir = std::env::current_exe().unwrap().parent().unwrap().to_owned();
    print!("{}", std::fs::read_to_string(dir.join("external-words")).unwrap());
    let status = std::fs::read_to_string(dir.join("level")).unwrap().parse().unwrap();
    std::process::exit(status);
}
"#,
    );
    let mut checks: Value = serde_json::from_slice(&std::fs::read(&probe.checks).unwrap()).unwrap();
    checks["checks"][0]["subject"] = json!("External contributions");
    checks["checks"][0]["notify_main_if_unowned"] = json!(true);
    checks["checks"][0]["command"] = json!([script, "worker", "external-pulls", "--check"]);
    std::fs::write(&probe.checks, checks.to_string()).unwrap();
    let report = |status, text: &str| {
        std::fs::write(&words, text).unwrap();
        probe.report(&w, status);
    };
    report(
        1,
        "1 external contributions · #1446 · fixture-user · First · abc",
    );
    assert_eq!(posts(&w).len(), 1);
    report(
        1,
        "1 external contributions · #1446 · fixture-user · First · abc",
    );
    assert_eq!(posts(&w).len(), 1);
    report(1, "2 external contributions · #1446 and #1447 · def");
    assert_eq!(posts(&w).len(), 2);
    assert!(posts(&w)[1]["body"].as_str().unwrap().contains("#1447"));
    report(7, "unavailable");
    assert_eq!(w.show()["conditions"][0]["level"], "unknown");
    assert_eq!(posts(&w).len(), 3);
    assert!(
        posts(&w)[2]["body"]
            .as_str()
            .unwrap()
            .contains("cannot be read")
    );
    report(7, "unavailable");
    assert_eq!(posts(&w).len(), 3);
    let stand = restart_with_main(&mut w);
    delivered_once(&stand, "#1446");
    std::fs::write(&words, "2 external contributions · #1446 and #1447 · def").unwrap();
    probe.report(&w, 1);
    assert_eq!(posts(&w).len(), 3);
    std::fs::write(&words, "3 external contributions · #1448 · ghi").unwrap();
    probe.report(&w, 1);
    assert_eq!(posts(&w).len(), 4);
}

#[test]
fn external_check_handles_pages_failure_timeout_and_recovery() {
    let w = Workspace::new();
    let probe = Probe::new(&w, None);
    let page1 = w.directory.path().join("pulls-page-1");
    let page2 = w.directory.path().join("pulls-page-2");
    let mode = w.directory.path().join("pulls-mode");
    let gh = w.directory.path().join("gh");
    let pull = |number| json!({"number":number,"state":"open","base":{"repo":{"full_name":"spilist/agent-company"}},"user":{"login":"fixture-user"},"title":"Synthetic contribution","author_association":"CONTRIBUTOR"});
    std::fs::write(
        &page1,
        json!((1..=50).map(pull).collect::<Vec<_>>()).to_string(),
    )
    .unwrap();
    std::fs::write(&page2, json!([pull(51)]).to_string()).unwrap();
    std::fs::write(&mode, "ok").unwrap();
    fixture_executable(
        &gh,
        r#"
fn main() {
    let dir = std::env::current_exe().unwrap().parent().unwrap().to_owned();
    let mode = std::fs::read_to_string(dir.join("pulls-mode")).unwrap();
    if mode == "slow" { std::thread::sleep(std::time::Duration::from_secs(11)); }
    let args = std::env::args().collect::<Vec<_>>().join(" ");
    let page = if args.contains("page=1") { 1 } else if args.contains("page=2") { 2 } else { std::process::exit(1) };
    if page == 2 && mode == "fail" { std::process::exit(1); }
    print!("{}", std::fs::read_to_string(dir.join(format!("pulls-page-{page}"))).unwrap());
}
"#,
    );
    let mut checks: Value = serde_json::from_slice(&std::fs::read(&probe.checks).unwrap()).unwrap();
    checks["checks"][0]["subject"] = json!("External contributions");
    checks["checks"][0]["command"] = json!([
        env!("CARGO_BIN_EXE_ac"),
        "worker",
        "external-pulls",
        "--check"
    ]);
    std::fs::write(&probe.checks, checks.to_string()).unwrap();
    let watch = || {
        let path = format!("{}:/usr/bin:/bin", w.directory.path().display());
        assert!(
            probe
                .watch(&w)
                .env("PATH", path)
                .arg("--once")
                .status()
                .unwrap()
                .success()
        );
        w.show()["conditions"][0].clone()
    };
    let good = watch();
    assert_eq!(good["level"], "attention");
    assert!(
        good["summary"]
            .as_str()
            .unwrap()
            .contains("51 external contributions")
    );
    std::fs::write(&mode, "fail").unwrap();
    assert_eq!(watch()["level"], "unknown");
    std::fs::write(&mode, "slow").unwrap();
    assert_eq!(watch()["level"], "unknown");
    std::fs::write(&mode, "ok").unwrap();
    assert_eq!(watch()["level"], "attention");
}

#[test]
fn missing_companion_capacity_is_an_unknown_standing_condition() {
    let w = Workspace::new();
    let probe = Probe::new(&w, None);
    let mut checks: Value = serde_json::from_slice(&std::fs::read(&probe.checks).unwrap()).unwrap();
    checks["checks"][0]["subject"] = json!("Integration PR lifecycle");
    std::fs::write(&probe.checks, checks.to_string()).unwrap();
    probe.report(&w, 0);
    let condition = &w.show()["conditions"][0];
    assert_eq!(condition["level"], "unknown");
    assert!(
        condition["summary"]
            .as_str()
            .unwrap()
            .contains("External contributions")
    );
    probe.report(&w, 1);
    let condition = &w.show()["conditions"][0];
    assert_eq!(condition["level"], "attention");
    let summary = condition["summary"].as_str().unwrap();
    assert!(
        summary.contains("probing") && summary.contains("External contributions monitor unknown")
    );
}

#[test]
fn an_already_told_integration_attention_reports_a_missing_companion_once() {
    let w = Workspace::new();
    let probe = Probe::new(&w, None);
    main(&w);
    let observed = w.apply("integration-attention", "probe", json!({"operation":"observe","valid_seconds":22,"unknown_seconds":1,"settle_seconds":1,"readings":[{"subject":"Integration PR lifecycle","level":"attention","summary":"Existing integration issue"}]}));
    let places = &observed["result"]["occurrences"];
    let key = places["open"][0]["key"].as_str().unwrap();
    let thread = places["main_conversation"].as_str().unwrap();
    w.apply(
        key,
        "probe",
        json!({"operation":"comment","thread":thread,"body":"Existing integration issue"}),
    );
    let mut checks: Value = serde_json::from_slice(&std::fs::read(&probe.checks).unwrap()).unwrap();
    checks["checks"][0]["subject"] = json!("Integration PR lifecycle");
    checks["checks"][0]["notify_main_if_unowned"] = json!(true);
    std::fs::write(&probe.checks, checks.to_string()).unwrap();
    probe.report(&w, 1);
    let notes = posts(&w);
    assert_eq!(notes.len(), 2);
    assert!(
        notes[1]["body"]
            .as_str()
            .unwrap()
            .contains("External contributions monitor unknown")
    );
    probe.report(&w, 1);
    assert_eq!(posts(&w).len(), 2);
}
