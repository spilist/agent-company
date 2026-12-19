use super::{Value, daily, fs, items, json, report, review, verdict};
use sha2_10::{Digest, Sha256};
use std::path::Path;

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
    let git = |args: &[&str]| review::git(dir, args).unwrap().trim().to_owned();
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
    review::git(dir, &["init", "-q"]).unwrap();
    let test =
        |name: &str, assertion: &str| format!("#[test]\nfn {name}() {{\n    {assertion};\n}}\n");
    let paid = test("pays_once", "assert_eq!(pay(1), 1)");
    let again = test("pays_once_again", "assert_eq!(pay(1), 1)");
    let helper = |assertion: &str| format!("pub fn check() {{\n    {assertion};\n}}\n");
    let day1 = commit(
        dir,
        &[
            ("src/a.rs", Some(&paid)),
            ("src/gone.rs", Some(&test("leaves", "assert!(left())"))),
            ("src/pay.rs", Some("fn pay() {}\n")),
            ("src/pay_test/helpers.rs", Some(&helper("assert!(paid())"))),
            ("tools/hook.rs", Some(&helper("assert!(hooked())"))),
            ("tools/unit_cases.rs", Some("fn case() {}\n")),
        ],
    );
    // Past deletions in the registry are not today's review.
    let past = json!([{"verdict":"delete"},{"verdict":"delete"},{"verdict":"delete"}]);
    let outside = tempfile::tempdir().unwrap();
    let registry = outside.path().join("registry.json");
    let record = json!({"test_review":{"reviewed":day1,"history":[]},"tests":past});
    fs::write(&registry, serde_json::to_vec(&record).unwrap()).unwrap();
    let read = || -> Value { serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap() };
    let at = |registry: &Value| review::review(dir, registry, "HEAD");
    let (reading, detail, _) = at(&read());
    assert_eq!(
        (reading["level"].as_str(), detail["state"].as_str()),
        (Some("ok"), Some("unchanged"))
    );
    assert!(
        reading["summary"]
            .as_str()
            .unwrap()
            .contains("No test candidates detected")
    );
    // Next day: a duplicate arrives beside the test it repeats, a test file goes, a helper, a
    // self-test runner and a case table without test markers change, and plain source changes.
    let day2 = commit(
        dir,
        &[
            ("src/a.rs", Some(&format!("{paid}{again}"))),
            ("src/gone.rs", None),
            (
                "spec/Delivery-AckLatest.cfg",
                Some("INVARIANT HeldWasGiven\n"),
            ),
            ("src/pay.rs", Some("fn pay() { }\n")),
            (
                "src/pay_test/helpers.rs",
                Some(&helper("assert!(paid_once())")),
            ),
            ("tools/hook.rs", Some(&helper("assert!(hooked_once())"))),
            ("tools/unit_cases.rs", Some("fn case() { }\n")),
        ],
    );
    let (reading, detail, _) = at(&read());
    assert_eq!(reading["level"], "attention");
    assert_eq!(
        detail["files"],
        json!([
            {"file":"src/a.rs","status":"M","tests_added":1,"tests_removed":0},
            {"file":"src/gone.rs","status":"D","tests_added":0,"tests_removed":1},
            {"file":"src/pay_test/helpers.rs","status":"M","tests_added":0,"tests_removed":0},
            {"file":"tools/hook.rs","status":"M","tests_added":0,"tests_removed":0},
            {"file":"tools/unit_cases.rs","status":"M","tests_added":0,"tests_removed":0}
        ])
    );
    assert!(
        reading["summary"]
            .as_str()
            .unwrap()
            .contains("+1 -1 markers")
    );
    assert_eq!(detail["source_edits"]["commits"], 2);
    assert!(detail["source_edits"].get("repeat").is_none());
    // A restart over the same state reads the same.
    assert_eq!(at(&read()).0, reading);
    // Only an explicit review with a reason moves the reviewed commit.
    for reason in [" ", "--to"] {
        assert!(review::advance(dir, &registry, reason, "HEAD", "day2").is_err());
    }
    assert_eq!(read()["test_review"]["reviewed"], day1);
    // What cannot be read is never "no change", and its cause stays one accepted line.
    let odd = format!("{}\n\u{200e}ü", "é".repeat(400));
    for reviewed in [
        json!(""),
        json!("0123456789abcdef0123456789abcdef01234567"),
        json!(odd),
        Value::Null,
    ] {
        let (reading, _, _) = at(&json!({"test_review":{"reviewed":reviewed}}));
        let summary = reading["summary"].as_str().unwrap();
        assert_eq!(reading["level"], "unknown", "{reviewed}");
        let hidden = |c: char| c.is_control() || crate::workspace::duty::generated::hidden(c);
        assert!(
            summary.chars().count() <= 280 && !summary.chars().any(hidden),
            "{summary}"
        );
    }
    // Reviewing: the duplicate goes and a real case is added; a review may stop at a named commit,
    // so what merged after the reader looked stays listed.
    let twice = test("pays_twice", "assert_eq!(pay(2), 2)");
    let day3 = commit(dir, &[("src/a.rs", Some(&format!("{paid}{twice}")))]);
    let later = commit(dir, &[("src/a.rs", Some(&format!("{paid}{twice}{again}")))]);
    let reason = "Removed pays_once_again: pays_once makes the same proof; kept pays_twice.";
    assert!(review::advance(dir, &registry, reason, &later, "day3").is_ok());
    fs::write(&registry, serde_json::to_vec(&record).unwrap()).unwrap();
    let written = review::advance(dir, &registry, reason, &day3, "day3").unwrap();
    assert_eq!(written, read());
    assert_eq!(read()["test_review"]["reviewed"], day3);
    assert_eq!(
        read()["test_review"]["history"],
        json!([{"from":day1,"to":day3,"date":"day3","files":5,"reason":reason}])
    );
    let (reading, detail, _) = at(&read());
    assert_eq!(reading["level"], "attention");
    assert_eq!(detail["files"][0]["tests_added"], 1);
    assert_eq!(
        detail["source_edits"]["repeat"],
        json!({"path":"src/a.rs","edits":3,"latest":later})
    );
    assert!(
        reading["summary"]
            .as_str()
            .unwrap()
            .contains("last reviewed day3")
    );
    // The range up to the reviewed commit itself is clear.
    let (reading, detail, _) = review::review(dir, &read(), &day3);
    assert_eq!(
        (reading["level"].as_str(), detail["state"].as_str()),
        (Some("ok"), Some("unchanged"))
    );
    // A review cannot go back before the reviewed commit, nor leave the checked-out history.
    assert!(review::advance(dir, &registry, reason, &day2, "day3").is_err());
    let side = review::git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=fixture",
            "commit-tree",
            &format!("{day3}^{{tree}}"),
            "-p",
            &day3,
            "-m",
            "side",
        ],
    )
    .unwrap();
    assert!(review::advance(dir, &registry, reason, side.trim(), "day3").is_err());
    assert_eq!(read()["test_review"]["reviewed"], day3);
    // It recurs the next day, in a browser spec too, and is shown again until reviewed.
    let spec = "test('no banner', async ({ page }) => {\n  await expect(page.getByText('Banner')).not.toBeVisible();\n});\n";
    commit(dir, &[("web/tests/pay.spec.ts", Some(spec))]);
    let (reading, detail, _) = at(&read());
    assert_eq!(reading["level"], "attention");
    let files: Vec<_> = detail["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["file"].as_str().unwrap())
        .collect();
    assert_eq!(files, ["src/a.rs", "web/tests/pay.spec.ts"]);
}

#[test]
fn overlord_exchange_counts_vendor_changes_until_the_reviewed_line_is_restamped() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    review::git(dir, &["init", "-q"]).unwrap();
    let up = "b2e8dea0c40836a9b906d8920f774793a762879d";
    let notes =
        |day: &str, extra: &str| format!("# Notes\n\nReviewed upstream `{up}` on {day}.\n{extra}");
    let notes_path = "vendor/overlord/AC-INTEGRATION.md";
    let stamped = commit(
        dir,
        &[
            (notes_path, Some(&notes("took upstream", ""))),
            ("vendor/overlord/src/a.rs", Some("fn a() {}\n")),
        ],
    );
    assert_eq!(daily::local(dir), Some((up.into(), stamped.clone(), 0)));
    // Outside the vendor tree and the notes' own prose are not local Overlord changes.
    commit(
        dir,
        &[
            ("src/other.rs", Some("fn b() {}\n")),
            (notes_path, Some(&notes("took upstream", "Taken: x.\n"))),
        ],
    );
    assert_eq!(daily::local(dir), Some((up.into(), stamped.clone(), 0)));
    commit(dir, &[("vendor/overlord/src/a.rs", Some("fn a() { }\n"))]);
    assert_eq!(daily::local(dir), Some((up.into(), stamped, 1)));
    let restamped = commit(
        dir,
        &[(
            notes_path,
            Some(&notes("kept the AC embed tweak", "Taken: x.\n")),
        )],
    );
    assert_eq!(daily::local(dir), Some((up.into(), restamped, 0)));
    let moved = "c".repeat(40);
    assert_eq!(daily::level(None, up, 0), "unknown");
    assert_eq!(daily::level(Some(up), up, 0), "ok");
    assert_eq!(daily::level(Some(up), up, 1), "attention");
    assert_eq!(daily::level(Some(&moved), up, 0), "attention");
    commit(dir, &[(notes_path, Some("# Notes\n"))]);
    assert_eq!(daily::local(dir), None);
}

#[test]
fn a_carried_candidate_outlives_the_review_that_moved_past_it_until_a_disposition_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    review::git(dir, &["init", "-q"]).unwrap();
    let pin = "assert!(!out.contains(\"banner\"));";
    let body = format!("#[test]\nfn a() {{\n    {pin}\n    assert_eq!(1, 1);\n}}\n");
    let day1 = commit(dir, &[("src/a.rs", Some(&body))]);
    let read = |carried: Value| {
        let registry = json!({"test_review":{"reviewed":day1,"carried":carried}});
        review::review(dir, &registry, "HEAD")
    };
    let entry = json!({"path":"src/a.rs","needle":pin,"owner":"main","source":"cand-1"});
    // The range is clean, yet the carried line keeps the reading at attention and counted.
    let (reading, detail, _) = read(json!([entry]));
    assert_eq!(reading["level"], "attention");
    assert_eq!(detail["carried"][0]["status"], "open");
    assert!(
        reading["summary"]
            .as_str()
            .unwrap()
            .contains("1 unreviewed")
    );
    // Moving the reviewed commit is not a resolution: the entry is untouched by advance.
    let registry = dir.join("registry.json");
    fs::write(
        &registry,
        serde_json::to_vec(&json!({"test_review":{"reviewed":day1,"carried":[entry]}})).unwrap(),
    )
    .unwrap();
    let data = review::advance(dir, &registry, "read the diff", "HEAD", "day2").unwrap();
    assert_eq!(data["test_review"]["carried"], json!([entry]));
    // A boundary kept with a reason is shown but no longer unreviewed.
    let mut kept = entry.clone();
    kept["kept"] = "refused write boundary".into();
    let (reading, detail, _) = read(json!([kept]));
    assert_eq!(
        (
            reading["level"].as_str(),
            detail["carried"][0]["status"].as_str()
        ),
        (Some("ok"), Some("kept"))
    );
    // The line goes: without a recorded reason it is `changed` and still counted; with one it is settled.
    commit(
        dir,
        &[(
            "src/a.rs",
            Some("#[test]\nfn a() {\n    assert_eq!(1, 1);\n}\n"),
        )],
    );
    let (reading, detail, _) = read(json!([entry]));
    assert_eq!(
        (
            reading["level"].as_str(),
            detail["carried"][0]["status"].as_str()
        ),
        (Some("attention"), Some("changed"))
    );
    let mut settled = entry.clone();
    settled["settled"] = "positive assertion on the next line catches the same fault".into();
    let (_, detail, _) = read(json!([settled]));
    assert_eq!(detail["carried"][0]["status"], "settled");
    // A removed file is never settled, and candidates no one could locate still count.
    commit(dir, &[("src/a.rs", None)]);
    let (_, detail, _) = read(json!([settled]));
    assert_eq!(detail["carried"][0]["status"], "changed");
    let registry = json!({"test_review":{"reviewed":day1,"carried_unlocated":3}});
    assert!(
        review::review(dir, &registry, "HEAD").0["summary"]
            .as_str()
            .unwrap()
            .contains("3 unlocated")
    );
    // A malformed list reads unknown, never zero.
    let (reading, _, _) = read(json!([{"path":"src/a.rs"}]));
    assert_eq!(reading["level"], "unknown");
}
