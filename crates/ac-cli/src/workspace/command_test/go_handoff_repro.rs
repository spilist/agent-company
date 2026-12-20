use super::*;

fn exhausted() -> Fixture {
    let mut f = setup();
    f.w.stop();
    fs::remove_file(f.root.join("resume-enabled")).unwrap();
    fs::remove_file(f.root.join("seat-enabled")).unwrap();
    f.w.start();
    f.register();
    f.take();
    let now = now_ms();
    let mut feed = quota(ACCOUNT, "go", now, 90.0, None);
    feed["accounts"][0]["windows"][2]["remaining"] = json!(0);
    feed["accounts"][0]["windows"][2]["resets_at"] = json!(now + 345600000);
    f.reset_quota(feed);
    f.stand.draft("u");
    for _ in 0..3 {
        let report = f.limit("go_limit", now);
        assert_eq!(report["standing"], "stalled");
        assert_eq!(report["act"], "look");
        assert!(f.model_posts().is_empty());
        assert!(!f.files.join("exit").exists());
    }
    let view = f.w.show();
    assert_eq!(view["journal"]["tasks"][0]["state"]["phase"], "running");
    assert_eq!(view["journal"]["tasks"][0]["current_sortie"], "ws-take");
    assert_eq!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["id"]
                .as_str()
                .is_some_and(|k| k.starts_with("worker-limit-")))
            .count(),
        1
    );
    assert_eq!(f.stand.posts(201).len(), 1);
    f
}

fn handoff(w: &Workspace) -> Value {
    let thread = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == TASK)
        .unwrap()
        .clone();
    json!({"operation":"assign","thread":TASK,"generation":thread["generation"],
        "expected":thread["basis"]["task"]["expected"],"session":STARTER,"reason":"Preserve a stopped worker's window and let main continue"})
}

fn end(f: &mut Fixture) {
    fs::write(f.root.join("stop-opencode"), "").unwrap();
    assert!(f.entering.wait().unwrap().success());
    assert!(f.files.join("status").exists());
    f.stand.set(vec![]);
}

fn submit_report(f: &Fixture) {
    f.w.apply(
        "reported",
        &f.name,
        json!({
            "operation":"report", "task":TASK, "expected":f.w.basis(), "sortie":"ws-take",
            "summary":"done", "evidence":[{"reference":"fixture","observation":"Finished"}]
        }),
    );
}

#[test]
fn gone_without_status_and_then_dirty_exit_keep_the_original_until_saved() {
    let mut f = exhausted();
    f.stand.set(vec![]);
    assert_eq!(f.pass()["standing"], "vanished");
    assert!(f.w.credential(&f.name).exists());
    fs::write(f.tree.join("unsaved"), "retain me").unwrap();
    end(&mut f);
    assert_eq!(f.pass()["standing"], "left_work");
    assert_eq!(
        fs::read_to_string(f.tree.join("unsaved")).unwrap(),
        "retain me"
    );
    assert!(f.w.credential(&f.name).exists());
    fs::rename(f.tree.join("unsaved"), f.root.join("saved")).unwrap();
    assert_eq!(f.pass()["act"], "release");
    let view = f.w.show();
    assert_eq!(view["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert!(view["journal"]["tasks"][0]["current_sortie"].is_null());
    assert!(!f.w.credential(&f.name).exists());
    assert_eq!(view["threads"][0]["session"], STARTER);
    assert_eq!(
        fs::read_to_string(f.root.join("saved")).unwrap(),
        "retain me"
    );
}

#[test]
fn exact_assignment_fences_old_reports_without_touching_the_original_pane() {
    let mut f = exhausted();
    let initial = f.w.basis();
    let request = handoff(&f.w);
    let draft = f.tree.join("unsaved");
    fs::write(&draft, "retain me").unwrap();
    let posts = f.stand.posts(409).len();
    f.w.apply("switch", STARTER, request.clone());
    f.w.apply("switch", STARTER, request.clone());
    let ready = f.w.show();
    assert_eq!(ready["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(ready["threads"][0]["session"], STARTER);
    f.w.reject("stale-switch", STARTER, request);
    f.w.reject(
        "old-retake",
        &f.name,
        json!({"operation":"take","task":TASK,"expected":f.w.basis()}),
    );
    let take = json!({"operation":"take","task":TASK,"expected":f.w.basis()});
    f.w.apply("new-owner", STARTER, take.clone());
    f.w.reject("double", STARTER, take);
    f.w.reject("old-late",&f.name,json!({"operation":"report","task":TASK,"expected":initial,"sortie":"ws-take","summary":"late","evidence":[{"reference":"fixture","observation":"late"}]}));
    assert_eq!(f.pass()["act"], "look");
    assert!(!f.files.join("exit").exists());
    assert!(f.entering.try_wait().unwrap().is_none());
    assert_eq!(fs::read_to_string(&draft).unwrap(), "retain me");
    assert_eq!(f.stand.posts(409).len(), posts);
    assert_eq!(f.stand.posts(201).len(), 1);
    let task = &f.w.show()["journal"]["tasks"][0];
    assert_eq!(task["current_sortie"], "ws-new-owner");
    assert_eq!(task["sorties"].as_array().unwrap().len(), 2);
    assert!(task["reports"].as_array().unwrap().is_empty());
}

#[test]
fn a_return_without_an_assignment_reoffers_only_after_the_original_exit() {
    let mut f = exhausted();
    f.w.apply("give-back", STARTER, return_request(&f.w));
    f.stand.set(vec![]);
    fs::write(f.files.join("status"), "not evidence").unwrap();
    assert_eq!(f.pass()["standing"], "vanished");
    assert!(f.w.credential(&f.name).exists());
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["current_sortie"],
        "ws-take"
    );
    fs::remove_file(f.files.join("status")).unwrap();
    end(&mut f);
    assert_eq!(f.pass()["act"], "release");
    assert!(!f.w.credential(&f.name).exists());
    let task = &f.w.show()["journal"]["tasks"][0];
    assert_eq!(task["state"]["phase"], "ready");
    assert!(task["current_sortie"].is_null());
}

#[test]
fn a_late_status_after_assignment_must_free_only_the_old_clean_slot() {
    let mut f = exhausted();
    f.w.apply("switch", STARTER, handoff(&f.w));
    f.w.apply(
        "new-owner",
        STARTER,
        json!({"operation":"take","task":TASK,"expected":f.w.basis()}),
    );
    end(&mut f);
    let result = f.pass();
    assert_eq!(
        result["act"], "release",
        "standing={} status={}",
        result["standing"], result["status"]
    );
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["current_sortie"],
        "ws-new-owner"
    );
    assert!(!f.w.credential(&f.name).exists());
}

#[test]
fn a_detached_commit_survives_the_original_workers_late_exit() {
    let mut f = exhausted();
    f.w.apply("switch", STARTER, handoff(&f.w));
    f.w.apply(
        "new-owner",
        STARTER,
        json!({"operation":"take","task":TASK,"expected":f.w.basis()}),
    );
    git(&f.tree, &["checkout", "--detach", "-q"]);
    git(
        &f.tree,
        &["commit", "-q", "--allow-empty", "-m", "unpublished"],
    );
    end(&mut f);
    assert_eq!(f.pass()["standing"], "left_work");
    assert!(f.w.credential(&f.name).exists());
    git(&f.tree, &["branch", "retain-fixture"]);
    assert_eq!(f.pass()["act"], "release");
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["current_sortie"],
        "ws-new-owner"
    );
}

#[test]
fn a_wait_and_a_visible_draft_survive_return_and_the_owner_quitting() {
    let mut f = exhausted();
    let old = handoff(&f.w);
    let give_back = return_request(&f.w);
    f.w.read_message(&f.name, "request", "Take it.");
    f.w.apply(
        "wait",
        &f.name,
        json!({
            "operation":"wait", "task":TASK, "expected":f.w.basis(), "sortie":"ws-take",
            "reason":"Need an answer", "resume_when":"Main responds", "uncertain":false
        }),
    );
    assert_eq!(old, handoff(&f.w));
    f.w.apply("return", STARTER, give_back);
    f.stand.draft("unsent text");
    f.pass();
    assert!(f.entering.try_wait().unwrap().is_none());
    assert!(!f.files.join("exit").exists());
    assert!(!f.files.join("exit-unreadable").exists());
    assert_eq!(f.stand.posts(409).len(), 1);
    end(&mut f);
    assert_eq!(f.pass()["act"], "release");
    let task = &f.w.show()["journal"]["tasks"][0];
    assert_eq!(task["state"]["phase"], "waiting");
    assert_eq!(task["latest_report"], "ws-wait");
}

#[test]
fn a_report_returned_to_main_must_preserve_unreadable_input() {
    let mut f = exhausted();
    let late = return_request(&f.w);
    f.w.read_message(&f.name, "request", "Take it.");
    submit_report(&f);
    f.w.apply("give-back", STARTER, late);
    fs::write(f.tree.join("unsaved"), "retain me").unwrap();
    let before = f
        .stand
        .posts(200)
        .iter()
        .filter(|p| p["key"] == "C-b")
        .count();
    let guards = f.stand.posts(409).len();
    f.pass();
    f.w.stop();
    f.w.start();
    f.pass();
    let result = f.pass();
    let after = f
        .stand
        .posts(200)
        .iter()
        .filter(|p| p["key"] == "C-b")
        .count();
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["state"]["phase"],
        "reported"
    );
    assert_eq!(
        after,
        before,
        "close requests after refusal, typed={} exit_mark={}",
        result["typed"],
        f.files.join("exit").exists()
    );
    assert!(!f.files.join("exit").exists());
    assert_eq!(f.stand.posts(409).len(), guards + 1);
    assert_eq!(result["act"], "look");
    assert_eq!(
        f.w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["subject"] == "Worker w5 exit blocked")
            .count(),
        1
    );
    assert_eq!(
        fs::read_to_string(f.tree.join("unsaved")).unwrap(),
        "retain me"
    );
    assert!(f.entering.try_wait().unwrap().is_none());
}

fn return_request(w: &Workspace) -> Value {
    let view = w.show();
    let t = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == TASK)
        .unwrap();
    json!({"operation":"return_thread","thread":TASK,"generation":t["generation"],"session":t["session"]})
}

#[test]
fn preserve_the_report_when_it_wins_and_refuse_a_delayed_return() {
    let f = exhausted();
    let give_back = return_request(&f.w);
    let old = handoff(&f.w);
    f.w.read_message(&f.name, "request", "Take it.");
    submit_report(&f);
    assert_eq!(
        old,
        handoff(&f.w),
        "report does not advance routing or expected"
    );
    f.w.apply("give-back", STARTER, give_back.clone());
    f.w.reject("late-return", STARTER, give_back);
    let task = &f.w.show()["journal"]["tasks"][0];
    assert_eq!(task["state"]["phase"], "reported");
    assert_eq!(task["latest_report"], "ws-reported");
}

#[test]
fn return_before_reassignment_fences_late_reports_and_keeps_the_original_clean_window() {
    let mut f = exhausted();
    let give_back = return_request(&f.w);
    f.w.read_message(&f.name, "request", "Take it.");
    let basis = f.w.basis();
    f.w.apply("give-back", STARTER, give_back.clone());
    f.w.apply("give-back", STARTER, give_back);
    f.w.stop();
    f.w.start();
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["state"]["phase"],
        "running"
    );
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["current_sortie"],
        "ws-take"
    );
    assert_eq!(f.w.basis(), basis);
    f.w.reject("late",&f.name,json!({"operation":"report","task":TASK,"expected":basis,"sortie":"ws-take","summary":"old","evidence":[{"reference":"fixture","observation":"late"}]}));
    f.w.apply("switch", STARTER, handoff(&f.w));
    let take = json!({"operation":"take","task":TASK,"expected":f.w.basis()});
    f.w.apply("new-owner", STARTER, take.clone());
    f.w.reject("duplicate", STARTER, take);
    assert_eq!(f.pass()["act"], "look");
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["current_sortie"],
        "ws-new-owner"
    );
    assert!(f.entering.try_wait().unwrap().is_none());
    assert!(!f.files.join("exit").exists());
    assert_eq!(f.stand.posts(201).len(), 1);
}

#[test]
fn ordinary_assignment_alone_can_reopen_a_report_that_just_won() {
    let f = exhausted();
    let old = handoff(&f.w);
    f.w.read_message(&f.name, "request", "Take it.");
    submit_report(&f);
    assert_eq!(old, handoff(&f.w));
    assert_eq!(
        f.w.show()["journal"]["tasks"][0]["state"]["phase"],
        "reported"
    );
    f.w.apply("stale", STARTER, old);
    let task = &f.w.show()["journal"]["tasks"][0];
    assert_eq!(task["state"]["phase"], "ready");
    assert!(task["current_sortie"].is_null());
    assert_eq!(task["reports"].as_array().unwrap().len(), 1);
}

#[test]
fn deliberate_administrative_assignment_still_wins_after_a_report_and_return() {
    let f = exhausted();
    let mut intent = handoff(&f.w);
    intent["reason"] = json!("Explicitly reopen even if the worker reports first");
    let give_back = return_request(&f.w);
    f.w.read_message(&f.name, "request", "Take it.");
    submit_report(&f);
    f.w.apply("return", STARTER, give_back.clone());
    let newer = handoff(&f.w);
    assert_ne!(newer["generation"], intent["generation"]);
    assert_eq!(newer["expected"], intent["expected"]);
    let before = f.w.show();
    let completed = &before["journal"]["tasks"][0];
    assert_eq!(completed["state"]["phase"], "reported");
    f.w.apply("intentional", STARTER, intent);
    f.w.reject("old-return", STARTER, give_back);
    let task = &f.w.show()["journal"]["tasks"][0];
    assert_eq!(task["state"]["phase"], "ready");
    assert_eq!(task["reports"], completed["reports"]);
}
