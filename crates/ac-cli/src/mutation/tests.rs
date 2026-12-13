use super::{Value, fs, items, json, report, verdict};
use sha2_10::{Digest, Sha256};

#[test]
fn cargo_output_distinguishes_a_kill_from_a_missing_test_or_build_failure() {
    assert_eq!(verdict(false, "error: could not compile"), "error:build");
    assert_eq!(
        verdict(false, "error: test failed, to rerun pass --lib"),
        "FAILED"
    );
    assert_eq!(
        verdict(true, "test result: ok. 0 passed; 0 failed"),
        "error:no-test-ran"
    );
    assert_eq!(
        verdict(true, "test result: ok. 1 passed; 0 failed"),
        "passed"
    );
}

#[test]
fn published_report_and_fresh_request_preserve_failure_and_registry_state() {
    let dir = tempfile::tempdir().unwrap();
    let request = dir.path().join("request.json");
    let path = dir.path().join("report.json");
    let publish = |names: &[String], rows: Value| {
        let summary = json!({"attempted":2,"expected_count":2,"survivors":names,"errors":[]});
        let ok = report::publish(
            Some(&path),
            Some(&request),
            summary,
            &json!({"survivors":rows}),
            names,
        )
        .unwrap();
        let mut saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let digest = saved.as_object_mut().unwrap().remove("sha256").unwrap();
        assert_eq!(
            digest,
            format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec_pretty(&saved).unwrap())
            )
        );
        let body: Value = serde_json::from_slice(&fs::read(&request).unwrap()).unwrap();
        assert_eq!(
            body["command"]["readings"][2]["level"],
            if ok { "ok" } else { "attention" }
        );
        (ok, body)
    };
    let rules = [
        ("workspace", "workspace"),
        ("delivery", "workspace/delivery"),
    ]
    .map(|(module, path)| items::Rule {
        spec: "journal",
        module: module.into(),
        rule: "granted".into(),
        file: format!("{}/src/{path}/generated.rs", env!("CARGO_MANIFEST_DIR")),
        test: String::new(),
    });
    let both: Vec<_> = items::build(&rules, None)
        .unwrap()
        .into_iter()
        .filter(|item| item.kind == "dispatch")
        .map(|item| item.name)
        .collect();
    let survivors = &both[..1];
    let row = json!([{"mutant":survivors[0],"reason":"fixture"}]);
    let (ok, first) = publish(survivors, json!([]));
    assert!(!ok);
    assert_eq!(first["command"]["readings"][3]["summary"], "Unlisted.");
    let (ok, mixed) = publish(&both, row.clone());
    assert!(!ok);
    let readings = &mixed["command"]["readings"];
    assert_eq!(readings[3]["summary"], "Registered.");
    assert_eq!(readings[4]["summary"], "Unlisted.");
    assert_ne!(readings[3]["subject"], readings[4]["subject"]);
    let (ok, second) = publish(survivors, row.clone());
    assert!(ok);
    assert_ne!(first["key"], second["key"]);
    assert!(!publish(&[], row).0);
    assert!(!publish(survivors, json!([{"mutant":survivors[0],"reason":" "}])).0);
}
