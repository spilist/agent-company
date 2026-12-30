use super::*;

#[test]
fn an_external_check_reports_changes_once_across_restart_and_unknown() {
    use std::os::unix::fs::PermissionsExt;
    let mut w = Workspace::new();
    let probe = Probe::new(&w, None);
    main(&w);
    let words = w.directory.path().join("external-words");
    let script = w.directory.path().join("external-check");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncat '{}'\nexit $(cat '{}')\n",
            words.display(),
            probe.level.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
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
    assert_eq!(posts(&w).len(), 2);
    let stand = restart_with_main(&mut w);
    delivered_once(&stand, "#1446");
    std::fs::write(&words, "2 external contributions · #1446 and #1447 · def").unwrap();
    probe.report(&w, 1);
    assert_eq!(posts(&w).len(), 2);
    std::fs::write(&words, "3 external contributions · #1448 · ghi").unwrap();
    probe.report(&w, 1);
    assert_eq!(posts(&w).len(), 3);
}

#[test]
fn external_check_handles_pages_failure_timeout_and_recovery() {
    use std::os::unix::fs::PermissionsExt;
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
    std::fs::write(&gh, format!("#!/bin/sh\nmode=$(cat '{}')\n[ \"$mode\" = slow ] && sleep 11\ncase \"$*\" in *page=1*) cat '{}';; *page=2*) [ \"$mode\" = fail ] && exit 1; cat '{}';; *) exit 1;; esac\n", mode.display(), page1.display(), page2.display())).unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o700)).unwrap();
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
