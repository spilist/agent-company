use super::*;

#[test]
fn an_external_check_reports_changes_once_across_restart_and_unknown() {
    let mut w = Workspace::new();
    let probe = Probe::new(&w, None);
    main(&w);
    let words = w.directory.path().join("external-words");
    let script = w.directory.path().join("external-check");
    crate::process_support::fixture(&script, "external-check");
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
    let pull = |number| json!({"number":number,"state":"open","base":{"repo":{"id":42,"full_name":"spilist/agent-company"}},"user":{"login":"fixture-user"},"title":"Synthetic contribution","author_association":"CONTRIBUTOR"});
    std::fs::write(
        &page1,
        json!((1..=49).map(pull).collect::<Vec<_>>()).to_string(),
    )
    .unwrap();
    let mut bot = pull(50);
    bot["user"]["login"] = json!("dependabot[bot]");
    std::fs::write(&page2, json!([bot, pull(51)]).to_string()).unwrap();
    std::fs::write(&mode, "ok").unwrap();
    crate::process_support::fixture(&gh, "external-gh");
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
    let failed = watch();
    assert_eq!(failed["level"], "unknown");
    assert!(
        failed["summary"]
            .as_str()
            .unwrap()
            .contains("could not tell")
    );
    std::fs::write(&mode, "bad-link").unwrap();
    assert_eq!(watch()["level"], "unknown");
    std::fs::write(&mode, "ok").unwrap();
    let mut duplicate = pull(1);
    duplicate["author_association"] = json!("OWNER");
    std::fs::write(&page2, json!([duplicate, pull(51)]).to_string()).unwrap();
    assert_eq!(watch()["level"], "unknown");
    std::fs::write(&page2, json!([pull(50), pull(51)]).to_string()).unwrap();
    std::fs::write(&mode, "slow").unwrap();
    let timed_out = watch();
    assert_eq!(timed_out["level"], "unknown");
    assert!(
        timed_out["summary"]
            .as_str()
            .unwrap()
            .contains("did not finish within 10 seconds")
    );
    assert_ne!(failed["summary"], timed_out["summary"]);
    std::fs::write(&mode, "ok").unwrap();
    assert_eq!(watch()["level"], "attention");

    let mut bot = pull(70);
    bot["user"]["login"] = json!("dependabot[bot]");
    bot["title"] = json!("Update a dependency");
    std::fs::write(&mode, "single").unwrap();
    std::fs::write(&page1, json!([bot.clone()]).to_string()).unwrap();
    let single = watch();
    assert_eq!(single["level"], "attention");
    assert!(
        single["summary"]
            .as_str()
            .unwrap()
            .contains("#70 · dependabot[bot] · Update a dependency")
    );
    let home = w.show()["home"]["stalled"]["external_contributions"].clone();
    assert!(
        home.as_str()
            .unwrap()
            .contains("#70 · dependabot[bot] · Update a dependency")
    );
    let mut ambiguous = pull(71);
    ambiguous["head"] = json!({"ref":"ac-report-0123456789abcdef0123456789abcdef","repo":{"full_name":"spilist/agent-company"}});
    std::fs::write(&page1, json!([bot, ambiguous.clone()]).to_string()).unwrap();
    let mixed = watch();
    assert_eq!(mixed["level"], "attention");
    let text = mixed["summary"].as_str().unwrap();
    assert!(text.contains("1 queue-like origin unknown") && text.contains("#70 · dependabot[bot]"));
    std::fs::write(&page1, json!([ambiguous]).to_string()).unwrap();
    assert_eq!(watch()["level"], "unknown");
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
