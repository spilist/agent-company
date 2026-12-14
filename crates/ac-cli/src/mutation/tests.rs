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
fn each_day_names_only_unjudged_candidates_and_moves_the_reviewed_commit_only_after_judgment() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    let test =
        |name: &str, assertion: &str| format!("#[test]\nfn {name}() {{\n    {assertion};\n}}\n");
    let paid = test("pays_once", "assert_eq!(pay(1), 1)");
    let again = test("pays_once_again", "assert_eq!(pay(1), 1)");
    let banner = test("no_banner", "assert!(!shown(\"{banner}\"))");
    let stranger = test("a_stranger_cannot_pay", "assert!(!pay_as(\"stranger\"))");
    let day1 = commit(dir, &[("src/a.rs", Some(&paid))]);
    // Past deletions in the registry are not today's review.
    let past = json!([{"verdict":"delete"},{"verdict":"delete"},{"verdict":"delete"}]);
    let mut registry = json!({"test_review":{"reviewed":day1,"verdicts":[]},"tests":past});
    let level = |r: &Value| {
        review::review(dir, r).0["level"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(level(&registry), "ok");
    // Next day: a moved test stays judged; a duplicate, an absence-only test and a refusal arrive.
    commit(
        dir,
        &[
            ("src/a.rs", None),
            (
                "src/b.rs",
                Some(&[paid.as_str(), &again, &banner, &stranger].concat()),
            ),
        ],
    );
    let (reading, detail, _) = review::review(dir, &registry);
    assert_eq!(reading["level"], "attention");
    let named = |d: &Value| -> Vec<(String, String)> {
        d["unjudged"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    t["test"].as_str().unwrap().into(),
                    t["candidate"].as_str().unwrap().into(),
                )
            })
            .collect()
    };
    let pairs = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect()
    };
    assert_eq!(
        named(&detail),
        pairs(&[
            ("pays_once_again", "duplicate-assertions"),
            ("no_banner", "absence-only"),
            ("a_stranger_cannot_pay", "absence-only")
        ])
    );
    // A restart over the same state reads the same.
    let again_read = review::review(dir, &registry);
    assert_eq!((again_read.0, again_read.1), (reading, detail));
    // The reviewed commit cannot move while a candidate has no judgment.
    assert!(review::advance(dir, &mut registry, "day2").is_err());
    assert_eq!(registry["test_review"]["reviewed"], day1);
    assert_eq!(level(&registry), "attention");
    // What cannot be read is never "no change".
    for reviewed in ["", "0123456789abcdef0123456789abcdef01234567"] {
        assert_eq!(
            level(&json!({"test_review":{"reviewed":reviewed}})),
            "unknown",
            "{reviewed}"
        );
    }
    assert_eq!(level(&json!({})), "unknown");
    // Judging: the duplicate and the absence pin go; the refusal is a real boundary and stays.
    let day3 = commit(
        dir,
        &[("src/b.rs", Some(&[paid.as_str(), &stranger].concat()))],
    );
    registry["test_review"]["verdicts"] = json!([{"file":"src/b.rs","test":"a_stranger_cannot_pay","reason":"Refused action: authority boundary."}]);
    review::advance(dir, &mut registry, "day3").unwrap();
    assert_eq!(registry["test_review"]["reviewed"], day3);
    assert_eq!(
        registry["test_review"]["history"],
        json!([{"from":day1,"to":day3,"date":"day3","changed":1,"kept":1}])
    );
    assert_eq!(registry["test_review"]["verdicts"], json!([]));
    assert_eq!(level(&registry), "ok");
    // It recurs the next day, in a browser spec too, and is named again.
    let spec = "test('no banner', async ({ page }) => {\n  await expect(page.getByText('Banner')).not.toBeVisible();\n});\n";
    commit(
        dir,
        &[
            (
                "src/b.rs",
                Some(&[paid.as_str(), &stranger, &again].concat()),
            ),
            ("web/tests/pay.spec.ts", Some(spec)),
        ],
    );
    let (reading, detail, _) = review::review(dir, &registry);
    assert_eq!(reading["level"], "attention");
    assert_eq!(
        named(&detail),
        pairs(&[
            ("pays_once_again", "duplicate-assertions"),
            ("no banner", "absence-only")
        ])
    );
    // A test marker the reader cannot follow makes the day unknown and names the file.
    commit(
        dir,
        &[(
            "src/c.rs",
            Some("#[test]\n// a\n// b\n// c\n// d\nfn late() {}\n"),
        )],
    );
    let (reading, _, _) = review::review(dir, &registry);
    assert_eq!(reading["level"], "unknown");
    assert!(reading["summary"].as_str().unwrap().contains("src/c.rs"));
}
