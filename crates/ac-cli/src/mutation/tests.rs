use super::{Built, Value, daily, fs, items, json, judge, report, review, switch};
use sha2_10::{Digest, Sha256};
use std::{io::Write, path::Path};

fn item(name: &str, kind: &'static str, text: &str, from: &str, to: &str) -> items::Item {
    let start = text.find(from).unwrap();
    items::Item {
        rule: items::Rule {
            spec: "journal",
            module: "m".into(),
            rule: "r".into(),
            file: "generated.rs".into(),
            test: format!("{}::a_chosen_mutant_decides_this_fixture", module_path!())
                .replacen("ac_cli::", "", 1),
        },
        kind,
        name: name.into(),
        mode: "body",
        start,
        end: start + from.len(),
        mutated: to.into(),
    }
}

#[test]
fn a_chosen_mutant_decides_this_fixture() {
    let Ok(chosen) = std::env::var("AC_MUTANT") else {
        return;
    };
    if chosen != "2" {
        writeln!(std::io::stderr(), "mutant {chosen} is active").unwrap();
    }
    match chosen.as_str() {
        "1" => panic!("the comparison noticed"),
        "3" => std::process::exit(9),
        "4" => std::thread::sleep(std::time::Duration::from_secs(60)),
        _ => (),
    }
}

#[test]
fn every_mutant_is_judged_and_only_an_active_one_survives_or_dies() {
    let text = "{ a }";
    let names = ["quiet", "noticed", "inactive", "left", "hung", "invalid"];
    let mut items: Vec<_> = names.map(|name| item(name, "eq", text, text, text)).into();
    let built = Built {
        binary: std::env::current_exe().unwrap(),
        dir: ".".into(),
        invalid: [(5, "a pattern is not covered".to_owned())].into(),
        _originals: None,
    };
    let (rows, errors) = judge(&built, &items, 3, 5);
    let reason = rows[5]["reason"].clone();
    let rows: Vec<_> = rows
        .iter()
        .map(|row| [&row["name"], &row["result"]].map(|text| text.as_str().unwrap()))
        .collect();
    let expected = [
        ["quiet", "passed"],
        ["noticed", "FAILED"],
        ["inactive", "error:inactive"],
        ["left", "error:runner"],
        ["hung", "error:timeout"],
        ["invalid", "error:build"],
    ];
    assert_eq!(rows, expected);
    assert_eq!(reason, "a pattern is not covered");
    assert!(errors.is_empty());

    items.truncate(1);
    items[0].rule.test = "no::such_test".into();
    let (rows, errors) = judge(&built, &items, 1, 5);
    assert!(rows.is_empty());
    assert_eq!(errors[0]["result"], "error:no-test-ran");
    let summary = json!({"attempted":0,"expected_count":1,"survivors":[],"errors":[]});
    let none = json!({"survivors":[]});
    let ok = report::publish(None, None, summary, &none, &[], json!({})).unwrap();
    assert!(!ok, "fewer ran than were generated");
}

#[test]
fn mutants_live_only_in_test_code_and_leave_the_product_text_as_it_was() {
    let text = "pub fn r(a: bool) -> bool {\n    a == true\n}\n#[cfg(test)]\npub fn rule(name: &str) -> V {\n    match name {\n        \"r\" => r(true).show(),\n    }\n}\n";
    let body = "{\n    a == true\n}";
    let own = [
        item("eq", "eq", text, body, "{\n    a != true\n}"),
        item("bool", "bool", text, body, "{\n    a == false\n}"),
        item("dispatch", "dispatch", text, "r(true).show()", "null"),
    ];
    let own: Vec<_> = own.iter().enumerate().collect();
    let done = switch::Switched::new(text, &own).text;
    assert_eq!(switch::released(&done), switch::released(text));
    assert!(done.contains("a != true") && done.contains("a == false"));
    assert!(done.contains("if mutant_switch::on(2) { null } else { r(true).show() }"));
    let leaked = done.replacen("#[cfg(test)]\n{", "{", 1);
    assert_ne!(switch::released(&leaked), switch::released(text));
    let changed = done.replacen("a == true", "a  ==  true", 1);
    assert_eq!(switch::released(&changed), switch::released(text));
    let changed = done.replace("    a == true\n}\n#", "    a\n}\n#");
    assert_ne!(switch::released(&changed), switch::released(text));
}

#[test]
fn a_mutant_that_does_not_compile_fails_the_run_until_the_registry_gives_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("report.json");
    let publish = |rows: Value, listed: Value| {
        let summary =
            json!({"attempted":2,"expected_count":2,"survivors":[],"errors":[],"invalid":rows});
        let data = json!({"survivors":[],"invalid":listed});
        let ok = report::publish(Some(&path), None, summary, &data, &[], json!({})).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        (ok, saved)
    };
    let row = json!([{"name":"m::r:bool","result":"error:build","reason":"pattern not covered"}]);
    let listed = json!([{"mutant":"m::r:bool","reason":"It repeats a match arm."}]);
    let (ok, saved) = publish(row.clone(), json!([]));
    assert!(!ok, "a new one shows");
    assert_eq!((&saved["errors"], &saved["invalid"]), (&row, &row));
    let (ok, saved) = publish(row.clone(), listed.clone());
    assert!(ok);
    assert_eq!((&saved["errors"], &saved["invalid"]), (&json!([]), &row));
    assert!(!publish(json!([]), listed).0, "a listed one compiles again");
    assert!(!publish(row, json!([{"mutant":"m::r:bool","reason":" "}])).0);
}

#[test]
fn the_ending_names_what_failed() {
    assert_eq!(
        daily::ending(true, true, true, true),
        "daily mutation check passed"
    );
    let release = daily::ending(true, true, true, false);
    assert!(release.contains("slot was not released") && !release.contains("the check failed"));
    assert!(daily::ending(false, true, true, true).contains("the check failed"));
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
    let outside = tempfile::tempdir().unwrap();
    let registry = outside.path().join("registry.json");
    let record = json!({"test_review":{"reviewed":day1,"history":[]}});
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
    let said = |head| daily::said(head, up, &moved, 3);
    let to_send = "; we changed 3 of its files since the last review. Reviewed ";
    assert!(said(Some(&moved)).starts_with(&format!("New overlord commits to review{to_send}")));
    assert!(said(Some(up)).starts_with(&format!("No new overlord commit{to_send}")));
    assert!(said(None).starts_with(&format!("Could not read overlord main{to_send}")));
    assert!(!said(Some(&moved)).contains(&moved) && !said(None).contains(up));
    commit(dir, &[(notes_path, Some("# Notes\n"))]);
    assert_eq!(daily::local(dir), None);
}
