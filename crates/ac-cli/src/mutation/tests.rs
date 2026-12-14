use super::{Value, fs, items, json, report, review, verdict};
use sha2_10::{Digest, Sha256};
use std::{path::Path, process::Command};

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
            json!({"subject":"mutation test review","level":"ok","summary":""}),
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
    assert_eq!(first["command"]["readings"][4]["summary"], "Unlisted.");
    let (ok, mixed) = publish(&both, row.clone());
    assert!(!ok);
    let readings = &mixed["command"]["readings"];
    assert_eq!(readings[4]["summary"], "Registered.");
    assert_eq!(readings[5]["summary"], "Unlisted.");
    assert_ne!(readings[4]["subject"], readings[5]["subject"]);
    let (ok, second) = publish(survivors, row.clone());
    assert!(ok);
    assert_ne!(first["key"], second["key"]);
    assert!(!publish(&[], row).0);
    assert!(!publish(survivors, json!([{"mutant":survivors[0],"reason":" "}])).0);
}

fn commit(dir: &Path, files: &[(&str, Option<&str>)]) -> String {
    for (path, text) in files {
        let path = dir.join(path);
        match text {
            Some(text) => {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap()
            }
            None => fs::remove_file(path).unwrap(),
        }
    }
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["add", "-A"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=fixture",
        "commit",
        "-qm",
        "day",
    ]);
    git(&["rev-parse", "HEAD"])
}

#[test]
fn many_survivors_keep_the_test_review_and_its_unknown_never_fails_the_run() {
    let names: Vec<String> = (0..60).map(|n| format!("m{n}")).collect();
    let rows: Vec<_> = names
        .iter()
        .map(|n| json!({"mutant":n,"reason":"fixture"}))
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let request = dir.path().join("request.json");
    let unknown = json!({"subject":"mutation test review","level":"unknown","summary":"Test review not observed: x."});
    let summary = json!({"attempted":60,"expected_count":60,"survivors":names,"errors":[]});
    let ok = report::publish(
        None,
        Some(&request),
        summary,
        &json!({"survivors":rows}),
        &names,
        unknown.clone(),
    )
    .unwrap();
    assert!(ok);
    let body: Value = serde_json::from_slice(&fs::read(&request).unwrap()).unwrap();
    let readings = body["command"]["readings"].as_array().unwrap();
    assert_eq!(readings.len(), 50);
    assert_eq!(readings[3], unknown);
}

#[test]
fn each_day_shows_changed_test_files_until_a_reasoned_review_moves_the_reviewed_commit() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap()
    };
    assert!(git(&["init", "-q"]).success());
    let test =
        |name: &str, assertion: &str| format!("#[test]\nfn {name}() {{\n    {assertion};\n}}\n");
    let paid = test("pays_once", "assert_eq!(pay(1), 1)");
    let again = test("pays_once_again", "assert_eq!(pay(1), 1)");
    let day1 = commit(
        dir,
        &[
            ("src/a.rs", Some(&paid)),
            ("src/pay.rs", Some("fn pay() {}\n")),
        ],
    );
    // Past deletions in the registry are not today's review.
    let past = json!([{"verdict":"delete"},{"verdict":"delete"},{"verdict":"delete"}]);
    let outside = tempfile::tempdir().unwrap();
    let registry = outside.path().join("registry.json");
    let save = |reviewed: &Value| {
        fs::write(
            &registry,
            serde_json::to_vec(
                &json!({"test_review":{"reviewed":reviewed,"history":[]},"tests":past}),
            )
            .unwrap(),
        )
        .unwrap()
    };
    save(&json!(day1));
    let read = || -> Value { serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap() };
    let (reading, detail, _) = review::review(dir, &read());
    assert_eq!(
        (reading["level"].as_str(), detail["state"].as_str()),
        (Some("ok"), Some("unchanged"))
    );
    // Next day: a duplicate test arrives beside the one it repeats, and plain source changes.
    commit(
        dir,
        &[
            ("src/a.rs", Some(&format!("{paid}{again}"))),
            ("src/pay.rs", Some("fn pay() { }\n")),
        ],
    );
    let (reading, detail, _) = review::review(dir, &read());
    assert_eq!(reading["level"], "attention");
    assert_eq!(
        detail["files"],
        json!([{"file":"src/a.rs","status":"M","tests_added":1,"tests_removed":0}])
    );
    // A restart over the same state reads the same.
    assert_eq!(review::review(dir, &read()).0, reading);
    // Only an explicit review with a reason moves the reviewed commit.
    assert!(review::advance(dir, &registry, " ", "day2").is_err());
    assert_eq!(read()["test_review"]["reviewed"], day1);
    // What cannot be read is never "no change", and its cause stays one accepted line.
    let odd = format!("{}\nü", "é".repeat(400));
    for reviewed in [
        json!(""),
        json!("0123456789abcdef0123456789abcdef01234567"),
        json!(odd),
        Value::Null,
    ] {
        let (reading, _, _) = review::review(dir, &json!({"test_review":{"reviewed":reviewed}}));
        let summary = reading["summary"].as_str().unwrap();
        assert_eq!(reading["level"], "unknown", "{reviewed}");
        assert!(
            summary.chars().count() <= 300 && !summary.chars().any(char::is_control),
            "{summary}"
        );
        let path = outside.path().join("other.json");
        fs::write(
            &path,
            serde_json::to_vec(&json!({"test_review":{"reviewed":reviewed}})).unwrap(),
        )
        .unwrap();
        assert!(review::advance(dir, &path, "reviewed", "day2").is_err());
    }
    // Reviewing: the duplicate goes, a real case is added, and the review records its range and reason.
    let twice = test("pays_twice", "assert_eq!(pay(2), 2)");
    let day3 = commit(dir, &[("src/a.rs", Some(&format!("{paid}{twice}")))]);
    let reason = "Removed pays_once_again: pays_once makes the same proof; kept pays_twice.";
    let written = review::advance(dir, &registry, reason, "day3").unwrap();
    assert_eq!(written, read());
    assert_eq!(read()["test_review"]["reviewed"], day3);
    assert_eq!(
        read()["test_review"]["history"],
        json!([{"from":day1,"to":day3,"date":"day3","files":1,"reason":reason}])
    );
    let (reading, detail, _) = review::review(dir, &read());
    assert_eq!(
        (reading["level"].as_str(), detail["state"].as_str()),
        (Some("ok"), Some("unchanged"))
    );
    assert!(
        reading["summary"]
            .as_str()
            .unwrap()
            .contains("last reviewed day3")
    );
    // It recurs the next day, in a browser spec too, and is shown again until reviewed.
    let spec = "test('no banner', async ({ page }) => {\n  await expect(page.getByText('Banner')).not.toBeVisible();\n});\n";
    commit(
        dir,
        &[
            ("src/a.rs", Some(&format!("{paid}{again}"))),
            ("web/tests/pay.spec.ts", Some(spec)),
        ],
    );
    let (reading, detail, _) = review::review(dir, &read());
    assert_eq!(reading["level"], "attention");
    let files: Vec<_> = detail["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["file"].as_str().unwrap())
        .collect();
    assert_eq!(files, ["src/a.rs", "web/tests/pay.spec.ts"]);
}
