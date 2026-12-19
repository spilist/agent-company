use super::*;

/// Main rejected the report after the automatic repair registered, with or without a later revision.
#[test]
fn rejected_repair_releases_the_keyless_restart_for_the_next_seat() {
    rejected_repair(Repair::Rejected);
    rejected_repair(Repair::Revised);
}

#[test]
fn a_repair_still_owed_or_claimed_after_the_reject_keeps_its_slot() {
    rejected_repair(Repair::Reported);
    rejected_repair(Repair::Claimed);
}

#[test]
fn a_relieved_main_continues_a_launch_the_previous_main_began() {
    rejected_repair(Repair::Relieved);
}

#[test]
fn a_relieved_main_reclaims_the_slot_of_a_launch_the_previous_main_began_once_main_rejected_it() {
    rejected_repair(Repair::RelievedAfterReject);
}

#[test]
fn a_committed_repair_assignment_keeps_its_slot() {
    rejected_repair(Repair::Returned);
    rejected_repair(Repair::AssignedThenRevised);
}

#[test]
fn a_repair_with_changes_another_session_or_a_commit_on_no_branch_keeps_its_slot() {
    rejected_repair(Repair::Guarded);
    rejected_repair(Repair::Unreferenced);
}

enum Repair {
    Accepted,
    Cancelled,
    Rejected,
    Revised,
    Reported,
    Relieved,
    RelievedAfterReject,
    Claimed,
    Returned,
    AssignedThenRevised,
    Guarded,
    Unreferenced,
}

fn out(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git").arg("-C").arg(root).args(args).output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn rejected_repair(case: Repair) {
    use crate::delegation::administration::administer;
    use std::fs;
    let (mut w, stand, root) = fixture();
    let project = project(&root, "Reported work");
    let commit = if matches!(case, Repair::Unreferenced) {
        // A reported commit that no branch contains.
        git(&project, &["checkout", "--quiet", "--detach"]);
        git(&project, &["commit", "--quiet", "--allow-empty", "--message", "Loose"]);
        let loose = out(&project, &["rev-parse", "HEAD"]);
        git(&project, &["checkout", "--quiet", "-"]);
        loose
    } else {
        out(&project, &["rev-parse", "HEAD"])
    };
    git(&project, &["commit", "--quiet", "--allow-empty", "--message", "Newer main"]);
    let picked = prepare(&w, &root, &project, "Repair");
    w.apply("old-report", "old-worker", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Reported","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit}));
    // The reporting worker ended and its pass returned the conversation to main.
    w.apply("back", STARTER, json!({"operation":"return_thread","thread":TASK,"generation":w.show()["threads"][0]["generation"],"session":"old-worker"}));
    w.stop();
    fs::write(root.join("resume-enabled"), "").unwrap();
    crate::process_support::fixture(&root.join("repair-provider"), "case-unit");
    let base = "b".repeat(40);
    let state = json!({"exists":true,"head":commit,"base":base,"conflict":false,"tested_head":commit,"tested_base":base,"tested_merge":"c".repeat(40),"ci":"failure"});
    fs::write(root.join("landing-state"), state.to_string()).unwrap();
    let mut slots = root.join("slots");
    if matches!(case, Repair::Cancelled) {
        let real = root.join("real-slots");
        if slots.exists() {
            fs::rename(&slots, &real).unwrap();
        } else {
            fs::create_dir(&real).unwrap();
        }
        std::os::unix::fs::symlink(&real, &slots).unwrap();
        slots = real;
    }
    let cwd = slots.join("1");
    let shell = pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
    );
    stand.set(vec![shell.clone()]);
    w.start();
    let (_, record) = super::super::super::worker_helpers::worker_record(&stand, TASK);
    let trigger = record["resume_trigger"].as_str().unwrap().to_owned();
    assert_eq!(record["resume_report"], "ws-old-report");
    let entry = super::super::super::worker_helpers::worker_entry(&stand);
    let name = entry["text"].as_str().unwrap().split_whitespace().last().unwrap().to_owned();
    let name = name.as_str();
    w.stop();
    fs::remove_file(root.join("resume-enabled")).unwrap();
    fs::remove_file(root.join("landing-state")).unwrap();
    w.start();
    let tree = cwd.join("tree");
    assert_eq!(out(&tree, &["rev-parse", "HEAD"]), commit);
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    // Replay a Claude registration from its native working directory. Codex starts one level up.
    let (engine, cwd) = if matches!(case, Repair::Accepted) {
        let path = tree.join(".worker/.ac/worker.json");
        let mut launch: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        launch["agent"] = json!("claude");
        launch["cwd"] = json!(tree);
        fs::write(path, launch.to_string()).unwrap();
        ("claude", tree.clone())
    } else {
        ("codex", cwd)
    };
    let agent = |id: &str| {
        pane(
            "%5",
            engine,
            id,
            "running",
            json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}),
        )
    };
    stand.set(vec![agent("native")]);
    let main = std::cell::Cell::new(STARTER);
    let run = || super::worker_ended_test::pass_as(&w, main.get(), name);
    let grant = format!("{name}-grant");
    let closed = || stand.posts(200).iter().any(|p| p["text"] == "x");
    let reject = |w: &Workspace| {
        w.apply("reject", "commander", json!({"operation":"assess","task":TASK,"expected":w.basis(),"report":"ws-old-report","verdict":"reject","summary":"Repair differently","evidence":[{"reference":"fixture","observation":"CI failed"}]}));
    };
    let relieve = || main.set(super::worker_ended_test::relieve_main(&w));
    if matches!(case, Repair::Relieved) {
        let source = w.show()["comments"][0]["source"].clone();
        let reason = "Started as a worker for this task";
        let proof = [STARTER, STARTER];
        assert!(administer(&w,&format!("{name}-register"),proof,json!({"operation":"register","session":name,"engine":"codex","provider_session":"native","label":name})).status.success());
        assert!(administer(&w,&grant,proof,json!({"operation":"grant","session":name,"scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["work"],"source":source,"reason":reason})).status.success());
        relieve();
        let first = run();
        assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
        assert!(w.credential(name).exists());
        assert_eq!(w.show()["threads"][0]["session"], name);
        assert!(grant_live(&w, &grant));
        assert!(!closed());
        assert!(run().status.success(), "a repeated pass replays");
        return;
    }
    if matches!(case, Repair::Reported) {
        // No judgment overtook the repair: it is assigned and receives its credential.
        assert!(run().status.success());
        assert!(w.credential(name).exists());
        assert_eq!(w.show()["threads"][0]["session"], name);
        assert!(!closed());
        return;
    }
    if matches!(case, Repair::Returned | Repair::AssignedThenRevised) {
        // Commit the repair's own launch requests without delivering their replies to pass.
        let proof = [STARTER, STARTER];
        let source = w.show()["comments"][0]["source"].clone();
        let reason = "Started as a worker for this task";
        assert!(administer(&w,&format!("{name}-register"),proof,json!({"operation":"register","session":name,"engine":"codex","provider_session":"native","label":name})).status.success());
        assert!(administer(&w,&grant,proof,json!({"operation":"grant","session":name,"scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["work"],"source":source,"reason":reason})).status.success());
        w.apply(&format!("{name}-assign"),STARTER,json!({"operation":"assign","session":name,"thread":TASK,"generation":w.show()["threads"][0]["generation"],"expected":w.basis(),"reason":reason,"resume_report":"ws-old-report","resume_trigger":trigger}));
        if matches!(case, Repair::AssignedThenRevised) {
            assert!(run().status.success());
            fs::remove_file(w.credential(name)).unwrap();
            w.apply("later",STARTER,json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Later","requirements":"Changed after assignment","consumer":"commander","reason":"New request"}));
            assert_eq!(w.show()["threads"][0]["session"], name);
        } else {
            w.apply("moved", STARTER, json!({"operation":"return_thread","thread":TASK,"generation":w.show()["threads"][0]["generation"],"session":name}));
        }
        // Ready at a later revision of the same generation, as after main's revise, but assigned.
        assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
        assert!(!run().status.success());
        assert!(!run().status.success());
        assert!(!w.credential(name).exists());
        assert!(grant_live(&w, &grant));
        assert!(!closed());
        return;
    }
    if matches!(case, Repair::Accepted | Repair::Cancelled) {
        if matches!(case, Repair::Accepted) {
            w.apply("accept", "commander", json!({"operation":"assess","task":TASK,"expected":w.basis(),"report":"ws-old-report","verdict":"accept","summary":"Verified","evidence":[{"reference":"fixture","observation":"Counterexample: work missing.\nRuled out by comparing the reported tree."}]}));
        } else {
            w.apply("cancel", "commander", json!({"operation":"cancel","task":TASK,"expected":w.basis(),"reason":"No longer needed"}));
        }
        let before = w.basis();
        // Registration and grant commit before assignment discovers the settled task.
        let refused = run();
        assert!(!refused.status.success());
        assert!(grant_live(&w, &grant));
        assert!(!closed());
        if matches!(case, Repair::Accepted) {
            let mut other = agent("other");
            other["pane"] = json!("%9");
            other["cwd"] = json!(tree.parent().unwrap());
            stand.set(vec![agent("native"), other]);
            let _ = run();
            assert!(!closed(), "another worker still occupies the slot parent");
            stand.set(vec![agent("native")]);
        }
        // The registration is obsolete, but an exact live pane can still contain a draft.
        let before_exit = stand.posts(200).len();
        assert!(run().status.success());
        assert_eq!(stand.posts(200).len(), before_exit, "the agent is still working");
        let mut idle = agent("native");
        idle["state"] = json!("idle");
        idle["task"]["finished_at"] = json!(1);
        stand.set(vec![idle]);
        stand.draft("Keep this unsent text");
        let _ = run();
        let denied = stand.posts(409);
        let exit = json!({"pane":"%5","expect_session_id":"native","expect_idle":true,
            "id":format!("{}-exit",record["request"].as_str().unwrap()),"text":"/exit","submit":true});
        assert_eq!(denied.last(), Some(&exit));
        assert!(!closed() && grant_live(&w, &grant) && !tree.join(".worker/.ac/exit").exists());
        stand.draft("");
        let uncertain = matches!(case, Repair::Cancelled);
        stand.answers(uncertain.then_some((500, "outcome unknown")));
        assert_eq!(run().status.success(), !uncertain);
        assert_eq!(stand.posts(if uncertain { 500 } else { 200 }).last(), Some(&exit));
        stand.answers(None);
        assert!(!run().status.success());
        assert_eq!(stand.posts(200).len(), before_exit + usize::from(!uncertain), "repeat idle must not resend");
        assert!(!closed());
        stand.set(vec![]);
        let missing = run();
        assert!(!missing.status.success(), "a missing listing is not an exit");
        assert!(String::from_utf8_lossy(&missing.stderr).contains("child exit unconfirmed"));
        assert!(grant_live(&w, &grant));
        fs::write(tree.join(".worker/.ac/status"), "0").unwrap();
        assert!(run().status.success());
        assert!(!grant_live(&w, &grant));
        assert!(!w.credential(name).exists());
        assert_eq!(w.basis(), before);
        let state: Value = serde_json::from_slice(&fs::read(root.join("slots/state.json")).unwrap()).unwrap();
        assert_eq!(state["slots"][0].get("holder"), Some(&Value::Null));
        return;
    }
    reject(&w);
    let refused = run();
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("Waiting report or restart trigger changed"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(!w.credential(name).exists());
    assert!(grant_live(&w, &grant));
    if matches!(case, Repair::RelievedAfterReject) {
        // The launch the previous main began is its own to reclaim for the main that replaced it.
        relieve();
    }
    let mut intent = "Finished";
    if matches!(case, Repair::Revised) {
        w.apply("changed", STARTER, json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Changed","requirements":"New intent","consumer":"commander","reason":"Updated"}));
        intent = "New intent";
    }
    if matches!(case, Repair::Claimed) {
        // Another session took the rejected task: a new generation the old repair must not touch.
        w.apply("reassign", STARTER, json!({"operation":"assign","thread":TASK,"generation":w.show()["threads"][0]["generation"],"expected":w.basis(),"session":"old-worker","reason":"Manual start"}));
        w.apply("claimed", "old-worker", json!({"operation":"take","task":TASK,"expected":w.basis()}));
        w.apply("reopened", STARTER, json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Reopened","requirements":"After a claim","consumer":"commander","reason":"Reopened"}));
    }
    if matches!(case, Repair::Claimed | Repair::Unreferenced) {
        let kept = run();
        assert!(!kept.status.success());
        assert!(String::from_utf8_lossy(&kept.stderr).contains("Waiting report or restart trigger changed"));
        stand.set(vec![]);
        assert!(!run().status.success());
        assert!(grant_live(&w, &grant));
        assert!(!closed());
        return;
    }
    if matches!(case, Repair::Guarded) {
        fs::write(tree.join("draft"), "keep").unwrap();
        assert!(!run().status.success());
        fs::remove_file(tree.join("draft")).unwrap();
        stand.set(vec![agent("other")]);
        assert!(!run().status.success());
        let mut unsure = agent("native");
        unsure["state_approx"] = json!(true);
        stand.set(vec![unsure]);
        // An unconfirmed pane identity waits for the next pass without acting.
        let _ = run();
        assert!(grant_live(&w, &grant));
        assert!(!closed());
        stand.set(vec![agent("native")]);
    }
    let revised = w.basis();
    fs::write(tree.join(".worker/.ac/status"), "0").unwrap();
    stand.set(vec![shell.clone()]);
    assert!(run().status.success());
    assert_eq!(stand.posts(200).last().unwrap()["text"], "x");
    stand.set(vec![]);
    super::revised_wait::released(&mut w, &stand, &root, shell, &agent, name, &revised, intent, main.get());
}

#[test]
fn finished_repair_accepted() {
    rejected_repair(Repair::Accepted);
}

#[test]
fn finished_repair_cancelled() {
    rejected_repair(Repair::Cancelled);
}

#[test]
fn an_answer_the_previous_main_wrote_starts_the_worker_after_a_relief() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "First");
    let checkpoint = String::from_utf8(Command::new("git").arg("-C").arg(&project).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap().trim().to_owned();
    git(&project, &["commit", "--quiet", "--allow-empty", "--message", "Advanced main"]);
    let picked = prepare(&w, &root, &project, "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":checkpoint}));
    w.apply("resume-answer", "z-main", json!({"operation":"comment","thread":TASK,"body":"Please continue"}));
    super::worker_ended_test::relieve_main(&w);
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    stand.set(vec![pane("%5", "shell", "", "running", json!({"session_id":null,"pid":77,"started":5,"cwd":root.join("slots/1")}))]);
    w.start();
    let (_, record) = super::super::super::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["resume_report"], "ws-old-wait");
    assert_eq!(record["resume_trigger"], "resume-answer");
}
