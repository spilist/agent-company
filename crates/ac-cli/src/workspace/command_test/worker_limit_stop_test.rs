use super::mac::comments;
use super::*;

fn private_close_requests(f: &Fixture) -> usize {
    [200, 409]
        .into_iter()
        .flat_map(|status| f.stand.posts(status))
        .filter(|r| r["key"] == "C-b" || r["text"] == "x")
        .count()
}

#[test]
fn private_local_limit_with_a_draft_is_not_an_exit() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    f.stand.draft("unsent words in composer");
    let _ = f.limit("free_limit", now_ms());
    let req = private_close_requests(&f);
    let status = f.files.join("status").exists();
    let exit = f.files.join("exit").exists();
    let live = f.entering.try_wait().unwrap().is_none();
    f.stand.set(vec![]);
    let after = f.pass();
    let phase = f.w.show()["journal"]["tasks"][0]["state"]["phase"].clone();
    eprintln!(
        "LOCAL close_parts={req} status={status} exit_mark={exit} real_fixture_child_live={live} after_missed_listing={} phase={phase}",
        after["act"]
    );
    assert!(
        req == 0 && !exit && !status && live && after["act"] != "release" && phase == "running"
    );
}

#[test]
fn private_staged_and_working_versions_both_survive() {
    let f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let file = f.tree.join("draft.txt");
    fs::write(&file, "staged version\n").unwrap();
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(&f.tree)
            .args(["add", "draft.txt"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(&file, "working version\n").unwrap();
    let _ = f.limit("free_limit", now_ms());
    let saved = Command::new("git")
        .arg("-C")
        .arg(&f.tree)
        .args(["show", ":draft.txt"])
        .output()
        .unwrap()
        .stdout;
    let staged = saved == b"staged version\n";
    let working = fs::read(&file).unwrap() == b"working version\n";
    eprintln!(
        "VERSIONS staged_retained={staged} working_retained={working} close_parts={}",
        private_close_requests(&f)
    );
    assert!(staged && working);
}

#[test]
fn private_replaced_provider_session_must_keep_its_pane() {
    let f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let mut next = f.pane("working", json!({"finished_at":null}));
    next["session_id"] = json!("new-session");
    f.stand.set(vec![f.limit_pane("free_limit", now_ms())]);
    f.stand.then(vec![next]);
    let _ = f.pass();
    let req = private_close_requests(&f);
    eprintln!(
        "REPLACED close_parts={req} exit_mark={}",
        f.files.join("exit").exists()
    );
    assert!(req == 0 && !f.files.join("exit").exists());
}

pub(super) fn private_agent_quit(f: &mut Fixture) {
    fs::write(f.root.join("stop-opencode"), "").unwrap();
    assert!(f.entering.wait().unwrap().success());
    fs::remove_file(f.root.join("stop-opencode")).unwrap();
    assert!(f.files.join("status").exists());
    f.stand.set(vec![]);
}

#[test]
fn private_report_during_quota_read() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let v = f.w.show();
    let original = v["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == TASK)
        .unwrap();
    f.w.apply("read","w5",json!({"operation":"acknowledge","thread":TASK,"comment":original["id"],"digest":original["source"]["snapshot"]}));
    let cmd=f.w.command("report","w5",json!({"operation":"report","task":TASK,"expected":f.w.basis_for(TASK),"sortie":v["journal"]["tasks"][0]["current_sortie"],"summary":"Reported and committed.","evidence":[{"reference":"fixture","observation":"Observed in fixture."}]}));
    let cmd = std::sync::Mutex::new(Some(cmd));
    f.stand.quota_feed(move || {
        if let Some(mut cmd) = cmd.lock().unwrap().take() {
            assert!(cmd.output().unwrap().status.success());
        }
        Some(quota(ACCOUNT, "go", now_ms(), 90.0, None))
    });
    let _ = f.limit("free_limit", now_ms());
    let v = f.w.show();
    let task = &v["journal"]["tasks"][0];
    let reported = task["reports"].as_array().unwrap().len();
    let close = private_close_requests(&f);
    let exit = f.files.join("exit").exists();
    let handed = comments(&f)
        .iter()
        .filter(|c| c["body"].as_str().is_some_and(|b| b.contains("handed")))
        .count();
    eprintln!(
        "DURING_READ reports={reported} phase={} close_parts={close} exit_mark={exit} handoffs={handed}",
        task["state"]["phase"]
    );
    let count = comments(&f).len();
    assert!(reported == 1 && close == 0 && !exit && handed == 0);
    private_agent_quit(&mut f);
    let end = private_release_after_report(&f);
    let after = f.w.show();
    let retained = after["journal"]["tasks"][0]["reports"] == task["reports"];
    eprintln!(
        "REPORT_EXIT retained={retained} phase={} act={}",
        after["journal"]["tasks"][0]["state"]["phase"], end["act"]
    );
    assert!(
        retained
            && end["act"] == "release"
            && after["journal"]["tasks"][0]["state"]["phase"] == "reported"
    );
    assert_eq!(comments(&f).len(), count);
}

#[test]
fn private_reread_saved_episode_after_retake() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let before = f.w.show()["journal"]["tasks"][0]["current_sortie"].clone();
    let _ = f.limit("free_limit", now_ms());
    f.w.apply("revise-later",STARTER,json!({"operation":"revise","task":TASK,"expected":f.w.basis(),"title":"Later","requirements":"Changed work","consumer":"commander","reason":"updated"}));
    f.w.apply(
        "take-again",
        "w5",
        json!({"operation":"take","task":TASK,"expected":f.w.basis()}),
    );
    let current = f.w.show()["journal"]["tasks"][0]["current_sortie"].clone();
    assert!(current.is_string() && current != before);
    private_agent_quit(&mut f);
    let pass = f.pass();
    let v = f.w.show();
    let retained = v["journal"]["tasks"][0]["current_sortie"] == current;
    eprintln!(
        "RETAKE retained={retained} act={} phase={}",
        pass["act"], v["journal"]["tasks"][0]["state"]["phase"]
    );
    assert!(retained && pass["act"] != "release");
}

#[test]
fn private_mixed_index_after_agent_quit() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let _ = f.limit("free_limit", now_ms());
    let path = f.tree.join("stage-later.txt");
    fs::write(&path, "version one").unwrap();
    assert!(
        Command::new("git")
            .arg("-C")
            .arg(&f.tree)
            .args(["add", "stage-later.txt"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(&path, "version two").unwrap();
    private_agent_quit(&mut f);
    let next = f.pass();
    let saved = Command::new("git")
        .arg("-C")
        .arg(&f.tree)
        .args(["show", ":stage-later.txt"])
        .output()
        .unwrap()
        .stdout;
    let staged = saved == b"version one";
    let working = fs::read(&path).unwrap() == b"version two";
    let prompt = f
        .condition()
        .is_some_and(|v| v.to_string().contains("staged"));
    eprintln!(
        "LATE_STAGE act={} staged={staged} working={working} warning={prompt}",
        next["act"]
    );
    assert!(staged && working && next["act"] != "release" && prompt);
}

#[test]
fn private_save_only_after_agent_quit_and_include_late_edits() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let path = f.tree.join("late.txt");
    fs::write(&path, "first").unwrap();
    let _ = f.limit("free_limit", now_ms());
    let early = comments(&f).len();
    fs::write(&path, "latest").unwrap();
    private_agent_quit(&mut f);
    let pass = f.pass();
    let notes = comments(&f);
    let saved = notes
        .first()
        .and_then(|v| v["body"].as_str())
        .and_then(|b| b.split(" at commit ").nth(1))
        .and_then(|r| r.split(';').next())
        .unwrap_or("HEAD");
    let late = Command::new("git")
        .arg("-C")
        .arg(&f.tree)
        .args(["show", &format!("{saved}:late.txt")])
        .output()
        .unwrap()
        .stdout
        == b"latest";
    eprintln!(
        "LATE_EDIT early_notes={early} final_notes={} late_saved={late} act={}",
        notes.len(),
        pass["act"]
    );
    assert!(late && early == 0 && notes.len() == 1 && pass["act"] == "look");
    assert_eq!(f.pass()["act"], "release");
    assert_eq!(comments(&f).len(), 1);
}

#[test]
fn private_pretake_does_not_release_a_live_worker() {
    let mut f = setup();
    f.stand.mac();
    f.stand.set(vec![f.limit_pane("free_limit", now_ms())]);
    assert_eq!(f.pass()["act"], "register");
    f.stand.draft("u");
    let look = f.pass();
    let advice = look["says"]
        .as_str()
        .is_some_and(|s| s.contains("copy unsent text"));
    f.stand.set(vec![]);
    let missing = f.pass();
    let live = f.entering.try_wait().unwrap().is_none();
    eprintln!(
        "PRETAKE advice={advice} live={live} missing_act={} close_parts={}",
        missing["act"],
        private_close_requests(&f)
    );
    assert!(advice && live && missing["act"] == "look" && private_close_requests(&f) == 0);
    private_agent_quit(&mut f);
    assert_eq!(f.pass()["act"], "release");
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
}

#[test]
fn private_report_after_pending_stop_keeps_the_input_and_the_report() {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    let v = f.w.show();
    let original = v["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == TASK)
        .unwrap();
    f.w.apply("read","w5",json!({"operation":"acknowledge","thread":TASK,"comment":original["id"],"digest":original["source"]["snapshot"]}));
    f.stand.draft("u");
    let _ = f.limit("free_limit", now_ms());
    f.w.apply("report","w5",json!({"operation":"report","task":TASK,"expected":f.w.basis_for(TASK),"sortie":v["journal"]["tasks"][0]["current_sortie"],"summary":"Reported and committed.","evidence":[{"reference":"fixture","observation":"Observed."}]}));
    let reports = f.w.show()["journal"]["tasks"][0]["reports"].clone();
    let pending = f.pass();
    let close = private_close_requests(&f);
    eprintln!(
        "AFTER_REPORT pending_act={} close_parts={close}",
        pending["act"]
    );
    assert!(pending["act"] == "look" && close == 0 && !f.files.join("exit").exists());
    private_agent_quit(&mut f);
    let end = private_release_after_report(&f);
    let v = f.w.show();
    eprintln!("AFTER_REPORT end_act={} says={}", end["act"], end["says"]);
    assert!(
        end["act"] == "release"
            && v["journal"]["tasks"][0]["reports"] == reports
            && v["journal"]["tasks"][0]["state"]["phase"] == "reported"
    );
}

fn private_release_after_report(f: &Fixture) -> Value {
    let busy = |v: &Value| {
        v["act"] == "look"
            && v["says"]
                .as_str()
                .is_some_and(|s| s.contains("Free-limit cleanup is busy"))
    };
    until("the entering process or a pass releases the slot", || {
        match f.try_pass() {
            None => Some(json!({"act":"release","says":"released by the entering process"})),
            Some(seen) if busy(&seen) => {
                assert_eq!(
                    f.w.show()["journal"]["tasks"][0]["state"]["phase"],
                    "reported"
                );
                None
            }
            Some(seen) => Some(seen),
        }
    })
}
