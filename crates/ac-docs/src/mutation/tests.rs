use super::{Built, Value, daily, fs, items, json, judge, report, switch};
use sha2_10::{Digest, Sha256};
use std::{io::Write, path::Path};

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn item(name: &str, kind: &'static str, text: &str, from: &str, to: &str) -> items::Item {
    let start = text.find(from).unwrap();
    items::Item {
        rule: items::Rule {
            spec: "journal".into(),
            module: "m".into(),
            rule: "r".into(),
            file: "generated.rs".into(),
            test: format!("{}::a_chosen_mutant_decides_this_fixture", module_path!()).replacen(
                "ac_docs::",
                "",
                1,
            ),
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
        tests: [(
            items[0].rule.test.clone(),
            (".".into(), std::env::current_exe().unwrap()),
        )]
        .into(),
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
    let ok = report::publish(None, None, summary, &none, &[]).unwrap();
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
        let ok = report::publish(Some(&path), None, summary, &data, &[]).unwrap();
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
        spec: "journal".into(),
        module: module.into(),
        rule: "granted".into(),
        file: format!(
            "{}/../ac-cli/src/{path}/generated.rs",
            env!("CARGO_MANIFEST_DIR")
        ),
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
    let many: Vec<String> = (0..60).map(|n| format!("m{n}")).collect();
    let capped = publish(&many, json!([])).1;
    let readings = capped["command"]["readings"].as_array().unwrap();
    assert_eq!(readings.len(), 50);
    assert_eq!(readings[49]["subject"], "mutation survivors overflow");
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
    let git = |args: &[&str]| git(dir, args).trim().to_owned();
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
fn overlord_exchange_counts_vendor_changes_until_the_reviewed_line_is_restamped() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    git(dir, &["init", "-q"]);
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
