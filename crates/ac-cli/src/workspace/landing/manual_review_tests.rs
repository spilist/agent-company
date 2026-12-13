use super::*;

#[test]
fn wording_edits_refresh_the_receipt_without_replacing_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let mut view = workspace();
    approve(&mut view);
    let hold = dir.join("hold");
    let final_body = ready_review("Final revision.");
    let first = std::cell::Cell::new(true);
    let result = attempt(&gh, &hold, "task", 7, true, || {
        let body = if first.replace(false) {
            ready_review("First revision.")
        } else {
            final_body.clone()
        };
        store(
            dir,
            "comments",
            json!([{"id":12,"user":{"login":"spilist"},"body":body}]),
        );
        Ok(view.clone())
    })
    .unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(&hold).unwrap()).unwrap();
    assert_eq!(saved["report"], "report");
    assert_eq!(saved["review"], result["review"]);
    let digest = crate::storage::digest(final_body.as_bytes());
    assert_eq!(
        saved["review"]["observation"],
        format!(
            "Reviewed head: {HEAD}, Blocker 0, answers {{}}, Base: {BASE}, review SHA256 {digest}"
        )
    );
    assert_eq!(result["merged"], MERGED);
    let sent: Value = serde_json::from_slice(&fs::read(dir.join("sent")).unwrap()).unwrap();
    assert_eq!(sent, json!({"sha":HEAD,"merge_method":"merge"}));
}

#[test]
fn changed_review_during_final_workspace_read_stops_before_reservation() {
    let ready = ready_review("Clear.");
    let mismatch = "review evidence matches=false";
    for (id, body, answered, reason) in [
        (12, ready.replace("Ready", "Draft"), false, "No complete"),
        (12, ready.replace(HEAD, MERGED), false, "No complete"),
        (12, ready.replace(BASE, MERGED), false, "No complete"),
        (14, ready.clone(), false, mismatch),
        (12, ready_review("**Blocker:** open"), false, "Blocker 1"),
        (12, ready_review("**Blocker:** new"), true, mismatch),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fake(dir);
        let gh = GitHub {
            repository: REPO,
            executable: &dir.join("gh"),
        };
        let mut view = workspace();
        approve(&mut view);
        let mut comments = vec![json!({"id":id,"user":{"login":"spilist"},"body":body,
            "updated_at":"2026-12-12T06:29:47Z"})];
        if answered {
            comments.push(
                json!({"id":13,"user":{"login":"worker"},"created_at":"2026-12-12T06:30:00Z",
                "body":"External answered: #1 fresh evidence"}),
            );
            store(dir, "comments", json!(comments));
            let second = receipt(&gh, 7, HEAD, &pull(&gh, 7, HEAD).unwrap())
                .unwrap()
                .evidence;
            view["journal"]["tasks"][0]["reports"][0]["evidence"]
                .as_array_mut()
                .unwrap()
                .push(second);
            fake(dir);
        }
        let hold = dir.join("hold");
        let read_once = std::cell::Cell::new(false);
        let result = attempt(&gh, &hold, "task", 7, false, || {
            if read_once.replace(true) {
                store(dir, "comments", json!(comments));
            }
            Ok(view.clone())
        });
        let err = result.unwrap_err().to_string();
        assert!(err.contains(reason), "{err}");
        assert!(!hold.exists() && !dir.join("sent").exists());
    }
}

#[test]
fn answered_findings_require_exact_evidence() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let read = || receipt(&gh, 7, HEAD, &pull(&gh, 7, HEAD).unwrap());
    let submit = |body: &str, posted: &str, answer: &str| {
        store(
            dir,
            "comments",
            json!([
            {"id":12,"user":{"login":"spilist"},"body":ready_review(body),"updated_at":"2026-12-11T23:57:09Z"},
            {"id":13,"user":{"login":"worker"},"created_at":posted,"body":format!("External answered: #1 {answer}")}]),
        );
    };
    let later = "2026-12-11T23:58:00Z";
    submit("**Blocker: first**", later, "evidence");
    let mut view = workspace();
    approve(&mut view);
    view["journal"]["tasks"][0]["reports"][0]["evidence"] = json!([read().unwrap().evidence]);
    let run = || attempt(&gh, &dir.join("hold"), "task", 7, true, || Ok(view.clone()));
    let edited = "**Blocker: first**\nAdditional context.";
    submit(edited, "2026-12-11T23:55:54Z", "evidence");
    assert!(run().unwrap_err().to_string().contains("0 answered"));
    submit("**Blocker: first**", later, "different answer");
    let err = run().unwrap_err().to_string();
    assert!(err.contains("review evidence matches=false"), "{err}");
    assert!(!dir.join("sent").exists() && !dir.join("hold").exists());
    submit(edited, later, "evidence");
    assert!(run().is_err());
    submit("**Blocker: different**", later, "evidence");
    let err = run().unwrap_err().to_string();
    assert!(err.contains("review evidence matches=false"), "{err}");
    assert!(!dir.join("sent").exists() && !dir.join("hold").exists());
    submit("**Blocker: first**", later, "evidence");
    assert_eq!(run().unwrap()["merged"], MERGED);
}

#[test]
fn receipt_for_another_base_stops_before_reservation() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let mut previous = pull(&gh, 7, HEAD).unwrap();
    previous["base"]["sha"] = json!(TRIAL);
    store(
        dir,
        "comments",
        json!([{"id":12,"user":{"login":"spilist"},
        "body":ready_review("No blockers.").replace(BASE, TRIAL)}]),
    );
    let mut view = workspace();
    approve(&mut view);
    view["journal"]["tasks"][0]["reports"][0]["evidence"] =
        json!([receipt(&gh, 7, HEAD, &previous).unwrap().evidence]);
    fake(dir);
    let hold = dir.join("hold");
    let err = attempt(&gh, &hold, "task", 7, true, || Ok(view.clone()))
        .unwrap_err()
        .to_string();
    assert!(err.contains("review evidence matches=false"), "{err}");
    assert!(!dir.join("sent").exists() && !hold.exists());

    let fresh = receipt(&gh, 7, HEAD, &pull(&gh, 7, HEAD).unwrap())
        .unwrap()
        .evidence;
    let run = |v: &Value, id: &str, row: &Value| {
        submit(
            &gh,
            &hold,
            "task",
            7,
            true,
            Source::Manual(Some((id, row))),
            || Ok(v.clone()),
        )
    };
    view["journal"]["tasks"][0]["reports"][0]["actor"] = json!("worker");
    assert!(run(&view, "report", &fresh).is_err());
    view["journal"]["tasks"][0]["reports"][0]["actor"] = json!("main");
    assert!(run(&view, "another", &fresh).is_err());
    let mut altered = fresh.clone();
    altered["observation"] = json!(fresh["observation"].as_str().unwrap().replace(BASE, TRIAL));
    assert!(run(&view, "report", &altered).is_err());
    let mut refused = view.clone();
    refused["comments"][0]["body"] = json!("Hold");
    assert!(run(&refused, "report", &fresh).is_err());
    assert!(!dir.join("sent").exists() && !hold.exists());
    let source = Source::Manual(Some(("report", &fresh)));
    let mut first = true;
    let changed = submit(&gh, &hold, "task", 7, true, source, || {
        if !first {
            store(
                dir,
                "comments",
                json!([{"id":12,"user":{"login":"spilist"},
                "body":ready_review("Revised after submission.")}]),
            );
        }
        first = false;
        Ok(view.clone())
    });
    assert!(
        changed
            .unwrap_err()
            .to_string()
            .contains("review evidence matches=false")
    );
    assert!(!dir.join("sent").exists() && !hold.exists());
    fake(dir);
    let result = run(&view, "report", &fresh).unwrap();
    assert_eq!(result["review"], fresh);
    assert_eq!(result["merged"], MERGED);
}

#[test]
fn legacy_reports_need_one_exact_receipt_for_both_reads() {
    let legacy = |text: &str| {
        let digest = crate::storage::digest(ready_review(text).as_bytes());
        json!({"reference":format!("https://github.com/{REPO}/pull/7#issuecomment-12"),
            "observation":format!("Reviewed head: {HEAD}, Blocker 0, answers {{}}, review SHA256 {digest}")})
    };
    let original = legacy("No blockers.");
    let revised = legacy("Revised.");
    for (rows, edit) in [
        (json!([original]), true),
        (json!([original, revised]), true),
        (json!([original]), false),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fake(dir);
        let gh = GitHub {
            repository: REPO,
            executable: &dir.join("gh"),
        };
        let mut view = workspace();
        approve(&mut view);
        view["journal"]["tasks"][0]["reports"][0]["evidence"] = rows;
        let hold = dir.join("hold");
        let first = std::cell::Cell::new(true);
        let result = attempt(&gh, &hold, "task", 7, true, || {
            if edit && !first.replace(false) {
                store(
                    dir,
                    "comments",
                    json!([{"id":12,"user":{"login":"spilist"},"body":ready_review("Revised.")}]),
                );
            }
            Ok(view.clone())
        });
        if edit {
            let err = result.unwrap_err().to_string();
            assert!(err.contains("review evidence matches=false"), "{err}");
            assert!(!dir.join("sent").exists() && !hold.exists());
        } else {
            assert_eq!(result.unwrap()["merged"], MERGED);
        }
    }
}
