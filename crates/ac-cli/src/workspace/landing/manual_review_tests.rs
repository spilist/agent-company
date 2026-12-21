use super::*;

#[test]
fn only_the_latest_main_decision_on_the_live_discussion_can_send_a_merge() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let hold = dir.join("hold");
    let run = |v: &Value| attempt(&gh, &hold, "task", 7, false, || Ok(v.clone()));
    let mut view = workspace();
    let review = json!({"id":12,"user":{"login":"spilist"},"body":format!("Independent review · Ready\nHead: `{HEAD}`\nBase: `{BASE}`\n\nTwo blockers in the implementation.")});
    let snapshot = |items: &[Value]| external::snapshot(REPO, 7, HEAD, BASE, items);
    let old = json!({"id":11,"user":{"login":"spilist"},"body":ready_review("Earlier review")});
    snapshot(std::slice::from_ref(&old)).unwrap();
    let body = review["body"].as_str().unwrap();
    let comment = |author: &str, text: &str| json!({"id":12,"user":{"login":author},"body":text});
    for invalid in [
        comment("spilist", &body.replace(BASE, TRIAL)),
        comment("spilist", &body.replace(BASE, &BASE[..8])),
        comment("worker", body),
        comment("spilist", body.split_once("\n\n").unwrap().0),
    ] {
        assert!(matches!(snapshot(&[old.clone(), invalid]), Err(e) if review_pending(e.as_ref())));
    }
    for text in [body.replace(HEAD, &HEAD[..8]), format!("Mention\n{body}")] {
        assert!(
            matches!(snapshot(&[comment("spilist", &text)]), Err(e) if review_pending(e.as_ref()))
        );
    }
    let reply = json!({"id":13,"user":{"login":"worker"},"body":"Evidence in the test."});
    store(dir, "comments", json!([review, reply]));
    let evidence = receipt(&gh, 7, HEAD, &pull(&gh, 7, HEAD).unwrap())
        .unwrap()
        .evidence;
    view["journal"]["tasks"][0]["reports"][0]["evidence"] = json!([evidence]);
    let decision = |v: &str| {
        json!({"thread":"task","report":"report","landing_review":true,"main_at_write":true,
        "body":json!({"verdict":v,"review":evidence}).to_string()})
    };
    let mut forged = decision("pass");
    forged["main_at_write"] = Value::Null;
    view["comments"] = json!([forged]);
    assert!(
        run(&view)
            .unwrap_err()
            .to_string()
            .contains("Main review required")
    );
    let pass = decision("pass");
    let mut amended = pass.clone();
    amended["amended"] = json!({});
    let mut malformed = pass.clone();
    malformed["body"] = json!("pass");
    for later in [
        amended,
        malformed,
        decision("unknown"),
        decision("blocker"),
        workspace()["comments"][0].clone(),
    ] {
        view["comments"] = json!([pass, later]);
        assert!(run(&view).is_err());
    }
    view["comments"] =
        json!([pass,{"thread":"task","landing_review":true,"main_at_write":true,"body":"Notice"}]);
    for changed in [
        json!([review]),
        json!([
            comment(
                "spilist",
                &ready_review("Two blockers in the implementation.")
            ),
            reply
        ]),
        json!([review,{"id":13,"user":{"login":"worker"},"body":"Withdrawn"}]),
        json!([{"id":14,"user":{"login":"spilist"},"body":review["body"]},reply]),
        json!([{"id":12,"user":{"login":"spilist"},"body":ready_review("Revised")},reply]),
    ] {
        store(dir, "next-comments", changed);
        let err = run(&view).unwrap_err();
        assert!(err.to_string().contains("Main review required"), "{err}");
        assert!(!hold.exists() && !dir.join("sent").exists());
        store(dir, "comments", json!([review, reply]));
    }
    fs::write(dir.join("review-reads"), "").unwrap();
    let stopped = attempt(&gh, &hold, "task", 7, false, || {
        let mut state = view.clone();
        if fs::read_to_string(dir.join("review-reads"))
            .unwrap()
            .lines()
            .count()
            == 2
        {
            state["comments"]
                .as_array_mut()
                .unwrap()
                .push(decision("blocker"));
        }
        Ok(state)
    });
    assert!(stopped.unwrap_err().is::<Blocker>());
    assert!(!hold.exists() && !dir.join("sent").exists());
    assert_eq!(run(&view).unwrap()["merged"], MERGED);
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
    let mut invalid = view.clone();
    invalid["journal"]["tasks"][0]["reports"][0]["evidence"][0]["observation"] = json!(format!(
        "Reviewed head: {HEAD}, Base: {TRIAL}, review SHA256 x"
    ));
    assert!(run(&invalid, "report", &fresh).is_err());
    store(
        dir,
        "next-comments",
        json!([{"id":12,"user":{"login":"spilist"},
                "body":ready_review("Revised after submission.")}]),
    );
    let changed = submit(&gh, &hold, "task", 7, true, source, || Ok(view.clone()));
    assert!(
        changed
            .unwrap_err()
            .to_string()
            .contains("Main review required")
    );
    assert!(!dir.join("sent").exists() && !hold.exists());
    fake(dir);
    let result = run(&view, "report", &fresh).unwrap();
    assert_eq!(result["review"], fresh);
    assert_eq!(result["merged"], MERGED);
}

#[test]
fn queue_requires_approval_for_this_integration_even_without_pixel_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let work = crate::workspace::landing::Work {
        task: "task".into(),
        report: "report".into(),
        commit: TRIAL.into(),
    };
    let candidate = Integration {
        final_check: true,
        resumed: false,
        work: &work,
        head: HEAD,
        base: BASE,
        tree: TREE,
    };
    let hold = dir.join("hold");
    let mut view = workspace();
    view["journal"]["tasks"][0]["reports"][0]["commit"] = json!(TRIAL);
    view["journal"]["tasks"][0]["reports"][0]["evidence"] = json!([]);
    let run = |view: &Value, candidate: &Integration| {
        let source = Source::Queue(candidate);
        submit(&gh, &hold, "task", 7, true, source, || Ok(view.clone()))
    };
    approve(&mut view);
    view["questions"][0]["options"] = json!([format!("Install {TRIAL}")]);
    view["comments"][0]["body"] = json!(format!("Install {TRIAL}"));
    assert_eq!(run(&view, &candidate).unwrap()["ready"], false);
    approve(&mut view);
    let checked = run(
        &view,
        &Integration {
            final_check: false,
            resumed: false,
            ..candidate
        },
    )
    .unwrap();
    assert_eq!(checked["ready"], true);
    assert!(!hold.exists() && !dir.join("sent").exists());
    assert!(
        run(
            &view,
            &Integration {
                tree: BASE,
                ..candidate
            }
        )
        .unwrap_err()
        .to_string()
        .contains("Verify tree differs")
    );
    store(
        dir,
        "comments",
        json!([{"id":12,"user":{"login":"spilist"},"body":ready_review("**Blocker** fix this")}]),
    );
    assert!(run(&view, &candidate).unwrap()["review_request"].is_string());
    let review = receipt(&gh, 7, HEAD, &pull(&gh, 7, HEAD).unwrap())
        .unwrap()
        .evidence;
    view["comments"][1]["body"] = json!(json!({"verdict":"blocker","review":review}).to_string());
    assert!(run(&view, &candidate).unwrap_err().is::<Blocker>());
    approve(&mut view);
    assert!(!hold.exists() && !dir.join("sent").exists());
    fake(dir);
    assert_eq!(run(&view, &candidate).unwrap()["merged"], MERGED);
    store(
        dir,
        "commit",
        json!({"sha":MERGED,"tree":{"sha":BASE},"parents":[{"sha":BASE},{"sha":HEAD}]}),
    );
    assert!(
        check_merged(&gh, &hold)
            .unwrap_err()
            .to_string()
            .contains("Merge tree differs")
    );
}

#[test]
fn silence_requires_two_internal_passes_and_a_fresh_main_judgment() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let work = crate::workspace::landing::Work {
        task: "task".into(),
        report: "report".into(),
        commit: TRIAL.into(),
    };
    let candidate = Integration {
        final_check: false,
        resumed: false,
        work: &work,
        head: HEAD,
        base: BASE,
        tree: TREE,
    };
    let mut view = workspace();
    view["journal"]["tasks"][0]["reports"][0]["commit"] = json!(TRIAL);
    approve(&mut view);
    let run = |v: &Value| {
        submit(
            &gh,
            &dir.join("hold"),
            "task",
            7,
            true,
            Source::Queue(&candidate),
            || Ok(v.clone()),
        )
    };
    for name in ["comments", "reviews", "inline"] {
        store(dir, name, json!([]));
    }
    let clock = dir.join(format!(
        "ac-review-wait-{}",
        crate::storage::digest(b"task")
    ));
    assert!(review_pending(&*run(&view).unwrap_err()));
    let mut start: Value = serde_json::from_slice(&fs::read(&clock).unwrap()).unwrap();
    start["since"] = json!(1000);
    start["tick"] = json!(start["tick"].as_i64().unwrap() - 1_200_000_000_000_i64);
    fs::write(&clock, start.to_string()).unwrap();
    let evidence = crate::workspace::landing::absence::collect(&gh, dir, &work, 7, HEAD, BASE)
        .unwrap()
        .evidence;
    let (_, notice) = external::Receipt {
        evidence: evidence.clone(),
    }
    .verdict(&json!({"comments":[]}), "task", "report");
    for passes in [json!(null), json!(["one", " one "]), json!(["one", "two"])] {
        view["comments"][1]["body"] =
            json!(json!({"verdict":"pass","review":evidence,"internal_passes":passes}).to_string());
        let actual = run(&view).unwrap();
        let body = view["comments"][1]["body"].as_str().unwrap();
        assert_eq!(
            external::answered(&notice, "task", "report", None, body, true),
            passes == json!(["one", "two"])
        );
        if passes == json!(["one", "two"]) {
            assert_eq!(actual["ready"], true, "{actual}");
        } else {
            assert!(
                actual["review_request"]
                    .as_str()
                    .unwrap()
                    .contains("internal_passes")
            );
        }
    }
    // A Verify rerun interrupts the observation: the aged sample cannot pass afterwards.
    let ci = fs::read_to_string(dir.join("ci")).unwrap();
    let mut rerun: Value = serde_json::from_str(&ci).unwrap();
    rerun["workflow_runs"][0]["status"] = json!("in_progress");
    rerun["workflow_runs"][0]["conclusion"] = Value::Null;
    store(dir, "ci", rerun);
    fs::write(&clock, start.to_string()).unwrap();
    assert!(run(&view).is_err());
    assert!(!clock.exists());
    fs::write(dir.join("ci"), ci).unwrap();
    assert!(review_pending(&*run(&view).unwrap_err()));
    assert!(clock.exists());
    // A later interval after a reset can start at the same UTC millisecond.
    let mut restarted = start.clone();
    restarted["tick"] = json!(start["tick"].as_i64().unwrap() + 1);
    fs::write(&clock, restarted.to_string()).unwrap();
    let actual = run(&view).unwrap();
    assert!(actual["review_request"].is_string(), "{actual}");
    for channel in ["reviews", "inline", "comments"] {
        fs::write(&clock, start.to_string()).unwrap();
        store(
            dir,
            channel,
            json!([{"id":12,"user":{"login":"spilist"},"body":"Review in progress"}]),
        );
        assert!(review_pending(&*run(&view).unwrap_err()));
        assert!(!clock.exists());
        store(dir, channel, json!([]));
        assert!(review_pending(&*run(&view).unwrap_err()));
    }
    for channel in ["comments", "reviews", "inline"] {
        fs::write(&clock, start.to_string()).unwrap();
        store(dir, channel, json!(null));
        assert!(!review_pending(&*run(&view).unwrap_err()));
        assert!(!clock.exists());
        store(dir, channel, json!([]));
    }
    for index in 0..8 {
        let mut other = start.clone();
        other["revision"][index] = json!("replaced");
        fs::write(&clock, other.to_string()).unwrap();
        assert!(review_pending(&*run(&view).unwrap_err()));
    }
    store(
        dir,
        "comments",
        json!([{"id":13,"user":{"login":"spilist"},"body":ready_review("Blocker arrived")}]),
    );
    assert!(
        run(&view).unwrap()["review_request"]
            .as_str()
            .unwrap()
            .contains("issuecomment-13")
    );
    assert!(!dir.join("sent").exists());
}

#[test]
fn completed_review_wait_requires_stable_receipt_and_completed_verify() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fake(dir);
    let gh = GitHub {
        repository: REPO,
        executable: &dir.join("gh"),
    };
    let work = crate::workspace::landing::Work {
        task: "task".into(),
        report: "report".into(),
        commit: TRIAL.into(),
    };
    let candidate = Integration {
        final_check: false,
        resumed: false,
        work: &work,
        head: HEAD,
        base: BASE,
        tree: TREE,
    };
    let mut view = workspace();
    view["journal"]["tasks"][0]["reports"][0]["commit"] = json!(TRIAL);
    view["comments"] = json!([]);
    let run = || {
        submit(
            &gh,
            &dir.join("hold"),
            "task",
            7,
            false,
            Source::Queue(&candidate),
            || Ok(view.clone()),
        )
    };
    let parked = run().unwrap();
    assert_eq!(parked["review_wait"], true);
    // A decision recorded while GitHub is read stays new to the parked check.
    let decision = |review: &Value, verdict: &str| {
        let mut after = view.clone();
        after["comments"] = json!([{"thread":"task","report":"report","landing_review":true,
            "main_at_write":true,"sequence":9,"amended":null,
            "body":json!({"review":review,"verdict":verdict}).to_string()}]);
        after
    };
    let resumed = Integration {
        resumed: true,
        ..candidate
    };
    let judged = |candidate: &Integration, before: &Value, after: &Value| {
        let mut views = vec![after.clone(), before.clone()];
        let source = Source::Queue(candidate);
        submit(&gh, &dir.join("hold"), "task", 7, false, source, || {
            Ok(views.pop().unwrap())
        })
        .unwrap()
    };
    let other = decision(&json!({"reference":"other","observation":"reply"}), "pass");
    assert_eq!(judged(&resumed, &view, &other)["decided"], Value::Null);
    let seen = judged(&resumed, &other, &other);
    assert_eq!(
        (&seen["review_wait"], &seen["decided"]),
        (&json!(true), &json!(9))
    );
    // A decision made before the first complete review, or an explicit unknown, keeps the lane.
    assert_ne!(judged(&candidate, &other, &other)["review_wait"], true);
    let unknown = decision(&parked["review"], "unknown");
    assert_ne!(judged(&resumed, &unknown, &unknown)["review_wait"], true);
    assert!(!dir.join("sent").exists());
    store(
        dir,
        "next-comments",
        json!([{"id":12,"user":{"login":"spilist"},"body":ready_review("Changed after first read.")}]),
    );
    assert_ne!(run().unwrap()["review_wait"], true);
    assert!(!dir.join("sent").exists());
    fake(dir);
    let mut ci: Value = serde_json::from_slice(&fs::read(dir.join("ci")).unwrap()).unwrap();
    ci["workflow_runs"][0]["status"] = json!("in_progress");
    ci["workflow_runs"][0]["conclusion"] = Value::Null;
    store(dir, "ci", ci);
    assert_ne!(run().unwrap()["review_wait"], true);
    assert!(!dir.join("sent").exists());
}
