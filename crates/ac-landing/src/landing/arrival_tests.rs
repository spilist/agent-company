use super::*;

#[test]
fn preparation_excludes_a_publication_fetch_until_git_is_done() {
    let dir = tempfile::tempdir().unwrap();
    let lock = checkout_lock(dir.path()).unwrap();
    assert!(super::super::lock(dir.path()).is_err());
    drop(lock);
    assert!(super::super::lock(dir.path()).is_ok());
}

#[test]
fn failed_preparations_yield_both_slots_to_other_reports() {
    let dir = tempfile::tempdir().unwrap();
    let reserve = |name: &str| Permit::reserve(dir.path().join(name));
    let one = reserve("one").unwrap();
    let two = reserve("two").unwrap();
    assert!(reserve("three").is_err());
    one.failed();
    two.failed();
    drop((one, two));
    assert!(reserve("one").is_err() && reserve("two").is_err());
    let _next = reserve("three").unwrap();
    assert!(reserve("four").is_ok());
}

#[test]
fn every_route_can_lead_but_never_for_its_own_author() {
    for (seed, name) in PROVIDERS.iter().enumerate() {
        assert_eq!(routes("muse", seed as u8).next(), Some(*name));
        assert_eq!(routes(name, seed as u8).count(), 4);
        assert!(!routes(name, seed as u8).any(|p| p == *name));
    }
}

#[test]
fn only_the_independent_pass_for_this_integration_releases_publication() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut work = Work {
        task: "task".into(),
        report: "first".into(),
        commit: "a".repeat(40),
    };
    let base = "b".repeat(40);
    let head = "c".repeat(40);
    let path = receipt(root, &work, &base);
    let row = json!({"author":PROVIDERS[0],"provider":PROVIDERS[1],"verdict":"pass","detail":"caller checked",
            "report":work.report,"commit":work.commit,"head":head,"base":base});
    for (field, value) in [
        ("head", "stale"),
        ("verdict", "defer"),
        ("provider", PROVIDERS[0]),
        ("detail", " "),
    ] {
        let mut wrong = row.clone();
        wrong[field] = json!(value);
        assert!(!valid(&wrong, &head, PROVIDERS[0]));
        fs::write(&path, wrong.to_string()).unwrap();
        assert_eq!(
            guard(root, &work, &base, &head).unwrap().unwrap()["terminal_hold"],
            true
        );
    }
    let held = json!({"verdict":"defer","attempts":[
            {"provider":"pi","route":"private path","result":"defer or invalid","reason":"private text"},
            {"provider":"private name","result":"private result"}
        ]}).to_string();
    fs::write(&path, &held).unwrap();
    let db = Connection::open_in_memory().unwrap();
    for _ in 0..2 {
        let error = stage(&db, root, root, &work, Some(&base))
            .unwrap_err()
            .to_string();
        assert!(error.starts_with("Arrival deferred.") && error.contains("pi"));
        assert!(!error.contains("private") && !error.contains(root.to_str().unwrap()));
        assert_eq!(fs::read_to_string(&path).unwrap(), held);
    }
    fs::write(&path, row.to_string()).unwrap();
    assert!(guard(root, &work, &base, &head).unwrap().is_none());
    assert!(guard(root, &work, "new-main", &head).unwrap().is_some());
    work.report = "replacement".into();
    assert!(guard(root, &work, &base, &head).unwrap().is_some());
}

#[test]
fn only_matched_evidence_can_describe_a_defer() {
    let mut row =
        json!({"head":"h","provider":"pi","verdict":"defer","detail":"private","reason":"private"});
    let hint = |row: &Value| {
        let mut record = defer(row, "h", "codex", "pi");
        assert!(!record.to_string().contains("private"));
        record["provider"] = json!("pi");
        guidance(&json!([record]))
    };
    assert_eq!(hint(&row), "pi review deferred");
    for (cause, text) in [
        ("incomplete", "pi review incomplete"),
        ("capacity", "pi wait for capacity"),
        ("login_required", "pi check reviewer sign-in"),
    ] {
        row["reason"] = json!(cause);
        assert_eq!(hint(&row), text);
    }
    for (key, value) in [
        ("head", "wrong"),
        ("provider", "agy"),
        ("detail", " "),
        ("verdict", "other"),
    ] {
        let mut bad = row.clone();
        bad[key] = json!(value);
        assert_eq!(hint(&bad), "pi invalid response");
    }
    assert_eq!(defer(&row, "h", "pi", "pi")["result"], "invalid");
    assert_eq!(guidance(&json!([SPLIT])), SPLIT);
    assert_eq!(
        guidance(&json!([
            {"provider":"agy","result":"refused","admission":"quota_unreadable"},
            {"provider":"claude","result":"refused","reason":"login_required"},
            {"provider":"opencode","result":"refused","admission":"exhausted"}
        ])),
        "agy check quota reading. claude admission refused. opencode wait for capacity"
    );
    assert_eq!(
        guidance(&json!([
            {"provider":"pi","result":"refused","admission":"skipped"},
            {"provider":"codex","result":"refused","admission":"off"},
            {"provider":"agy","result":"refused","admission":"settings_unreadable"}
        ])),
        "pi disabled by settings. codex disabled by settings. agy check settings"
    );
    assert_eq!(guidance(&json!([])), "check receipt");
    assert_eq!(
        guidance(&json!([{"provider":"private name","result":"defer"}])),
        "check receipt"
    );
    assert_eq!(
        guidance(&json!([{"provider":"pi","result":"other"}])),
        "pi check receipt"
    );
}
