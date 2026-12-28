use super::*;

#[test]
fn held_open_question_survives_unrelated_unnamed_ask_and_restart() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (mission, a) = create_work(&w, &main);
    let mut other = work(&w, &main, &mission);
    other["title"] = json!("Second independent task");
    let b = w.apply("second-work", "worker-a", other)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(a, b);
    let ask_for = |w: &Workspace, task: &str, body: &str, supersedes: Option<&str>| {
        let mut q = question(w, &main, "commander");
        q["body"] = json!(body);
        q["about"] = json!({"kind":"thread","id":task});
        q["affects"] = json!([{"kind":"task","id":task}]);
        q["supersedes"] = json!(supersedes);
        q
    };
    let first = w.apply(
        "decision-a",
        "worker-a",
        ask_for(&w, &a, "Install now?", None),
    )["result"]
        .clone();
    say(&w, "hold", "commander", &main, "Hold until the review.");
    let digest = found(&w.show(), "comments", "id", "hold")["source"]["snapshot"].clone();
    w.apply(
        "ack-hold",
        "worker-a",
        json!({"operation":"acknowledge","thread":main,"comment":"hold","digest":digest}),
    );
    let offers =
        |w: &Workspace, actor: &str| inbox(w, actor)["main_brief"]["possible_answers"].clone();
    let before = offers(&w, "worker-a");
    assert!(
        before
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["question"] == "decision-a" && v["comment"] == "hold"),
        "{before}"
    );
    for (key, body) in [
        ("unrelated-diff", "Review another change?"),
        ("unrelated-same", "Install now?"),
    ] {
        let out = w
            .command(key, "worker-a", ask_for(&w, &b, body, None))
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success()
                && err.contains("decision-a")
                && err.contains("supersedes")
                && err.contains("another conversation"),
            "{key}: {err}"
        );
    }
    let reused =
        w.apply("retry-a", "worker-a", ask_for(&w, &a, "Install now?", None))["result"].clone();
    assert_eq!(reused["id"], first["id"]);
    assert_eq!(w.show()["questions"].as_array().unwrap().len(), 1);

    w.stop();
    w.start();
    let view = w.show();
    assert_eq!(
        view["decisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["question"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["decision-a"]
    );
    let tasks = view["goals"][0]["work"].as_array().unwrap();
    let undecided = |id: &str| tasks.iter().find(|t| t["task"] == id).unwrap()["undecided"].clone();
    assert_eq!(undecided(&a), true);
    assert_eq!(undecided(&b), false);
    assert_eq!(offers(&w, "worker-a"), before);

    w.apply(
        "answer-a",
        "commander",
        answer(&main, "decision-a", &first["response_basis"]),
    );
    let after = w.show();
    assert_eq!(after["decisions"], json!([]));
    let tasks = after["goals"][0]["work"].as_array().unwrap();
    assert_eq!(
        tasks.iter().find(|t| t["task"] == a).unwrap()["undecided"],
        false
    );

    let old = w.apply("open-a2", "worker-a", ask_for(&w, &a, "Ship now?", None))["result"].clone();
    let next = w.apply(
        "correct-a2",
        "worker-a",
        ask_for(&w, &a, "Ship after checks?", Some("open-a2")),
    )["result"]
        .clone();
    assert_eq!(next["supersedes"], "open-a2");
    let bad_supersede = w
        .command(
            "wrong-supersede",
            "worker-a",
            ask_for(&w, &a, "Another?", Some("open-a2")),
        )
        .output()
        .unwrap();
    let bad_err = String::from_utf8_lossy(&bad_supersede.stderr);
    assert!(
        !bad_supersede.status.success()
            && bad_err.contains("correct-a2")
            && bad_err.contains("supersedes"),
        "{bad_err}"
    );
    w.apply("handover", "worker-b", binding(1, "worker-b"));
    w.stop();
    w.start();
    w.reject(
        "late-a2",
        "commander",
        answer(&main, "open-a2", &old["response_basis"]),
    );
    let view = w.show();
    assert_eq!(view["decisions"][0]["question"], "correct-a2");
    w.apply(
        "answer-a3",
        "commander",
        answer(&main, "correct-a2", &next["response_basis"]),
    );
    assert_eq!(w.show()["decisions"], json!([]));

    w.apply("open-a4", "worker-b", ask_for(&w, &a, "One more?", None));
    w.apply(
        "withdraw-a4",
        "worker-b",
        json!({"operation":"withdraw_question","thread":main,"question":"open-a4","reason":"Done"}),
    );
    let withdrawn_named = w
        .command(
            "supersede-withdrawn",
            "worker-b",
            ask_for(&w, &a, "After withdrawal?", Some("open-a4")),
        )
        .output()
        .unwrap();
    let withdrawn_err = String::from_utf8_lossy(&withdrawn_named.stderr);
    assert!(
        !withdrawn_named.status.success()
            && withdrawn_err.contains("already withdrawn")
            && withdrawn_err.contains("omit supersedes"),
        "{withdrawn_err}"
    );
    let bad_after_withdraw = w
        .command(
            "wrong-after-withdraw",
            "worker-b",
            ask_for(&w, &a, "After withdrawal?", Some("correct-a2")),
        )
        .output()
        .unwrap();
    let bad_after_err = String::from_utf8_lossy(&bad_after_withdraw.stderr);
    assert!(
        !bad_after_withdraw.status.success()
            && bad_after_err.contains("open-a4")
            && bad_after_err.contains("omit supersedes"),
        "{bad_after_err}"
    );

    let basis = found(&w.show(), "threads", "id", &b)["basis"].clone();
    w.apply("open-b","commander",json!({"operation":"question","thread":b,"basis":basis,"body":"Keep it?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    let held = |w: &Workspace| {
        let work = w.show()["goals"][0]["work"].clone();
        let row = work.as_array().unwrap().iter().find(|t| t["task"] == b);
        row.unwrap()["undecided"].clone()
    };
    w.apply("rescope-b","commander",json!({"operation":"revise","task":b,"expected":w.basis_for(&b),"title":"B again","requirements":"Check it again.","consumer":"commander","reason":"New evidence"}));
    assert_eq!(held(&w), true, "a passed question still holds open work");
    w.apply(
        "drop-b",
        "commander",
        json!({"operation":"cancel","task":b,"expected":w.basis_for(&b),"reason":"Not needed."}),
    );
    assert_eq!(held(&w), false, "a passed question holds no cancelled work");
}
