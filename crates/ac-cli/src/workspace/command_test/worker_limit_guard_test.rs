use super::*;

#[test]
fn a_refusal_ends_its_episode_and_an_unknown_outcome_retries_the_identical_request() {
    let f = taken(false);
    f.stand.answers(Some((409, "pane does not run the expected idle OpenCode session")));
    let refused = f.limit("free_limit", 0);
    assert!(says(&refused).contains("Go fallback refused"), "{refused}");
    f.stand.answers(None);
    let kept = f.pass();
    assert!(says(&kept).contains("Go fallback refused"), "{kept}");
    let row = f.condition().unwrap();
    assert!(row["summary"].as_str().unwrap().contains("Go fallback refused"), "{row}");
    assert_eq!(f.model_posts().len(), 1, "a definite refusal is not retried");

    let sent = || {
        let id = f.saved()["episode"].clone();
        let posts = f.model_posts().into_iter().filter(|post| post["id"] == id);
        posts.collect::<Vec<_>>()
    };
    f.stand.answers(Some((500, "maybe")));
    let unknown = f.limit("free_limit", 1);
    assert!(says(&unknown).contains("outcome is unknown"), "{unknown}");
    assert_eq!(sent().len(), 1);
    assert_eq!(f.model_posts().len(), 2, "a new episode uses its own request id");
    assert_eq!(f.saved()["state"], "uncertain");
    assert!(f.condition().is_some());
    f.go_credit(0.0);
    let blocked = f.pass();
    assert!(says(&blocked).contains("Go fallback unavailable"), "{blocked}");
    assert_eq!(sent().len(), 1);
    assert_eq!(f.saved()["state"], "blocked");
    f.go_credit(70.0);
    for (index, busy) in [
        "agent waits for an answer",
        "pane is in a tmux mode",
        "agent state is unknown",
    ]
    .into_iter()
    .enumerate()
    {
        f.stand.answers(Some((409, busy)));
        let retried = f.pass();
        assert!(says(&retried).contains("outcome is unknown"), "{busy}: {retried}");
        assert_eq!(sent().len(), index + 2);
        assert_eq!(f.saved()["state"], "uncertain");
    }
    f.stand.answers(None);
    let switched = f.pass();
    assert!(says(&switched).contains("switched to opencode-go/custom"), "{switched}");
    let posts = sent();
    assert_eq!(posts.len(), 5, "{posts:?}");
    assert!(posts.iter().all(|post| *post == posts[0]), "{posts:?}");
    assert_eq!(f.saved()["state"], "done");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    f.pass();
    assert_eq!(sent().len(), 5);

    f.stand.answers(Some((500, "maybe")));
    f.limit("free_limit", 2);
    f.stand.answers(Some((409, "switch succeeded; continuation refused; paid model may remain; stop for a decision; restoring opencode/custom-free was refused; OpenCode refused prompt (409): agent is not idle; OpenCode refused model switch (409)")));
    f.pass();
    f.stand.answers(None);
    let stopped = f.pass();
    let warning = "continuation refused; paid model may remain; stop for a decision";
    assert!(says(&stopped).contains(warning), "{stopped}");
    let row = f.condition().unwrap();
    assert!(row["summary"].as_str().unwrap().contains(warning), "{row}");
    assert_eq!(f.saved()["state"], "failed");
    assert_eq!(sent().len(), 2);
    f.working();
    f.pass();
    assert!(f.condition().is_none());
    assert_eq!(sent().len(), 2);
}

#[test]
fn nothing_is_sent_or_published_before_its_recovery_state_is_saved() {
    let f = taken(false);
    assert_eq!(f.pass()["act"], "wait");
    let path = f.files.join("free-limit.json");
    mode(&path, 0o444);
    f.go_credit(0.0);
    let blocked = f.limit("free_limit", 0);
    assert!(says(&blocked).contains("Go balance is exhausted"), "{blocked}");
    assert!(f.condition().is_none(), "no board reading without saved intent");
    f.go_credit(70.0);
    let unsaved = f.pass();
    assert!(says(&unsaved).contains("recovery state could not be saved"), "{unsaved}");
    assert!(f.model_posts().is_empty(), "no request without saved uncertainty");
    assert!(f.condition().is_none());
    mode(&path, 0o644);
    f.go_credit(0.0);
    f.pass();
    assert!(f.condition().is_some());
}

#[test]
fn a_state_change_during_the_quota_read_stops_before_the_switch() {
    let f = taken(false);
    f.show_limit("free_limit", 0);
    let cancel = json!({"operation":"cancel","task":TASK,"expected":f.w.basis(),"reason":"Race"});
    let mut cancel = Some(f.w.command("cancel-race", "commander", cancel));
    let canceling = std::sync::Mutex::new(move || {
        if let Some(mut cancel) = cancel.take() {
            succeeded(cancel.output().unwrap());
        }
    });
    f.stand.quota_feed(move || {
        (canceling.lock().unwrap())();
        Some(quota(ACCOUNT, "go", now_ms(), 70.0, None))
    });
    let out = pass_command(&f.w).output().unwrap();
    assert!(!out.status.success(), "the canceled wait refuses the pass");
    assert!(f.model_posts().is_empty(), "{:?}", f.model_posts());
    let row = f.condition().expect("a blocked board reading");
    let summary = row["summary"].as_str().unwrap();
    assert!(summary.contains("the worker task or take changed before recovery"), "{summary}");
    assert_eq!(f.saved()["state"], "blocked");
}

#[test]
fn a_free_limit_before_take_shows_the_reason_then_recovers_and_types_no_exit() {
    let f = entered(false);
    f.go_credit(0.0);
    f.show_limit("free_limit", 0);
    assert_eq!(f.pass()["act"], "register");
    let looks = |reason: &str| {
        let output = f.pass();
        assert_eq!(output["standing"], "finished", "{output}");
        assert_eq!(output["act"], "look", "{output}");
        let said = says(&output);
        assert!(said.contains(reason) && said.contains("no exit was typed"), "{said}");
        assert!(!said.contains("Typing the exit text"), "{said}");
        assert!(!f.stand.posts(200).iter().any(|post| post["text"] == "exit"));
    };
    looks("Go balance is exhausted");
    assert!(f.model_posts().is_empty());
    let row = f.condition().expect("a pre-take board reason");
    assert_eq!(row["session"], "w5");
    assert!(row["summary"].as_str().unwrap().contains("Go balance is exhausted"), "{row}");

    f.go_credit(70.0);
    looks("switched to opencode-go/custom and queued continuation");
    let posts = f.model_posts();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert_eq!(f.saved()["episode"], posts[0]["id"]);
    assert_eq!(f.saved()["state"], "done");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    f.working();
    let waiting = f.pass();
    assert_eq!(waiting["act"], "wait", "{waiting}");
    assert_eq!(f.model_posts().len(), 1);
}

#[test]
fn a_contended_release_keeps_the_key_with_or_without_a_reading_until_retry() {
    let f = taken(false);
    fs::write(f.files.join("exit"), "").unwrap();
    f.stand.set(vec![]);
    let guard = f.hold_limit_lock();
    let waits = || {
        let waiting = f.pass();
        assert_eq!(waiting["act"], "look", "{waiting}");
        assert!(says(&waiting).contains("free-limit board reading could not be cleared"), "{waiting}");
        assert!(f.w.credential("w5").exists(), "the key stays while the slot retries");
    };
    waits();
    f.w.apply("late-reading", "w5", json!({"operation":"observe","valid_seconds":3600,"readings":[
        {"subject":"Worker w5 free limit","level":"attention","summary":"Published late"}
    ]}));
    waits();
    drop(guard);
    let released = f.pass();
    assert_eq!(released["act"], "release", "{released}");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    assert!(!f.w.credential("w5").exists(), "the released worker key is removed");
}
