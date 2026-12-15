use super::*;
#[test]
fn revised_wait_releases_the_keyless_restart_for_the_next_seat() {
    revised_wait(Recovery::Normal);
    revised_wait(Recovery::Revoked);
    revised_wait(Recovery::Twice);
    revised_wait(Recovery::Uncertain);
}

#[test]
fn a_claim_after_the_wait_keeps_the_restart_slot() {
    revised_wait(Recovery::Claimed);
}

#[test]
fn committed_restart_assignment_needs_the_current_route_and_revision() {
    revised_wait(Recovery::Returned);
    revised_wait(Recovery::Revised);
}

enum Recovery {
    Normal,
    Revoked,
    Twice,
    Claimed,
    Returned,
    Revised,
    Uncertain,
}
fn revised_wait(case: Recovery) {
    use crate::delegation::administration::administer;
    use std::fs;
    let (mut w, stand, root) = fixture();
    let picked = prepare(&w, &root, &project(&root, "First"), "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":matches!(case, Recovery::Uncertain)}));
    w.apply("back", STARTER, json!({"operation":"return_thread","thread":TASK,"generation":w.show()["threads"][0]["generation"],"session":"old-worker"}));
    w.apply(
        "answer",
        STARTER,
        json!({"operation":"comment","thread":TASK,"body":"Continue"}),
    );
    w.stop();
    let cwd = root.join("slots/1");
    let shell = pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
    );
    stand.set(vec![shell.clone()]);
    fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
    let entry = super::super::super::worker_helpers::worker_entry(&stand);
    let name = entry["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap();
    w.stop();
    fs::remove_file(root.join("resume-enabled")).unwrap();
    w.start();
    let tree = cwd.join("tree");
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    let agent = |id: &str| {
        pane(
            "%5",
            "codex",
            id,
            "running",
            json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}),
        )
    };
    stand.set(vec![agent("native")]);
    let run = || super::worker_ended_test::pass_raw(&w, name);
    let grant = format!("{name}-grant");
    if matches!(case, Recovery::Returned | Recovery::Revised) {
        // Commit the launch requests through AC without delivering their replies to pass.
        let proof = [STARTER, STARTER];
        let source = w.show()["comments"][0]["source"].clone();
        let reason = "Started as a worker for this task";
        assert!(administer(&w,&format!("{name}-register"),proof,json!({"operation":"register","session":name,"engine":"codex","provider_session":"native","label":name})).status.success());
        assert!(administer(&w,&grant,proof,json!({"operation":"grant","session":name,"scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["work"],"source":source,"reason":reason})).status.success());
        w.apply(&format!("{name}-assign"),STARTER,json!({"operation":"assign","session":name,"thread":TASK,"generation":w.show()["threads"][0]["generation"],"expected":w.basis(),"reason":reason,"resume_report":"ws-old-wait","resume_trigger":"answer"}));
        if matches!(case, Recovery::Revised) {
            assert!(run().status.success());
            fs::remove_file(w.credential(name)).unwrap();
            w.apply("later",STARTER,json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Later","requirements":"Changed after assignment","consumer":"commander","reason":"New request"}));
            assert_eq!(w.show()["threads"][0]["session"], name);
            assert!(!run().status.success());
            assert!(!w.credential(name).exists());
            assert!(stand.posts(200).iter().all(|p| p["text"] != "x"));
            return;
        }
        w.apply("moved", STARTER, json!({"operation":"return_thread","thread":TASK,"generation":w.show()["threads"][0]["generation"],"session":name}));
        let before = w.show();
        assert!(!run().status.success());
        assert!(!w.credential(name).exists());
        assert_eq!(w.show()["grants"], before["grants"]);
        assert!(
            w.show()["threads"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["id"] == TASK && t["session"] == STARTER)
        );
        assert!(stand.posts(200).iter().all(|p| p["text"] != "x"));
        return;
    }
    w.apply("changed", STARTER, json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Changed","requirements":"New intent","consumer":"commander","reason":"Updated"}));
    let mut revised = w.basis();
    let mut intent = "New intent";
    let first = run();
    assert!(!first.status.success());
    assert!(!w.credential(name).exists());
    assert!(
        w.show()["grants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["id"] == grant && g["revoked_at"].is_null())
    );
    if matches!(case, Recovery::Revoked) {
        fs::write(tree.join("draft"), "keep").unwrap();
        assert!(!run().status.success());
        fs::remove_file(tree.join("draft")).unwrap();
        stand.set(vec![agent("other")]);
        assert!(!run().status.success());
        stand.set(vec![agent("native")]);
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(name)
                .output()
                .unwrap()
                .status
                .success()
        );
        let key = fs::read(w.credential(name)).unwrap();
        let _ = run();
        assert_eq!(fs::read(w.credential(name)).unwrap(), key);
        fs::remove_file(w.credential(name)).unwrap();
        let other = w.apply("other-route","commander",json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Separate discussion","session":name}))["result"]["thread"].clone();
        assert!(!run().status.success());
        let view = w.show();
        let route = view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == other)
            .unwrap();
        assert_eq!(route["session"], name);
        w.apply("return-other",STARTER,json!({"operation":"return_thread","thread":other,"generation":route["generation"],"session":name}));
        assert!(stand.posts(200).iter().all(|p| p["text"] != "x"));
    }
    if matches!(case, Recovery::Twice) {
        // Main revises again before the stale pane closes.
        w.apply("again", STARTER, json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Again","requirements":"Second intent","consumer":"commander","reason":"Updated again"}));
    }
    if matches!(case, Recovery::Claimed) {
        // A claim starts another work generation; reopening it does not displace the old restart.
        w.apply("reassign", STARTER, json!({"operation":"assign","thread":TASK,"generation":w.show()["threads"][0]["generation"],"expected":w.basis(),"session":"old-worker","reason":"Manual start"}));
        w.apply("claimed", "old-worker", json!({"operation":"take","task":TASK,"expected":w.basis()}));
        w.apply("reopened", STARTER, json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Reopened","requirements":"After a claim","consumer":"commander","reason":"Reopened"}));
        assert!(!run().status.success());
        stand.set(vec![]);
        assert!(!run().status.success());
        assert!(
            w.show()["grants"]
                .as_array()
                .unwrap()
                .iter()
                .any(|g| g["id"] == grant && g["revoked_at"].is_null())
        );
        assert!(stand.posts(200).iter().all(|p| p["text"] != "x"));
        return;
    }
    fs::write(tree.join(".worker/.ac/status"), "0").unwrap();
    stand.set(vec![shell.clone()]);
    assert!(run().status.success());
    assert_eq!(stand.posts(200).last().unwrap()["text"], "x");
    stand.set(vec![]);
    if matches!(case, Recovery::Twice) {
        // Main revises again after the stale pane closed and before its slot is released.
        w.apply("latest", STARTER, json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Latest","requirements":"Latest intent","consumer":"commander","reason":"Updated again"}));
        revised = w.basis();
        intent = "Latest intent";
    }
    if matches!(case, Recovery::Revoked) {
        // The pane disappeared and the revoke committed, but the caller lost both replies.
        assert!(
            administer(
                &w,
                &format!("{name}-revoke"),
                [STARTER, STARTER],
                json!({"operation":"revoke","grant":grant,"reason":"The worker session ended"})
            )
            .status
            .success()
        );
    }
    released(&mut w, &stand, &root, shell, &agent, name, &revised, intent);
}

/// The displaced attempt's release revokes its grant and frees the slot, so one other worker
/// started by the seat loop in that slot takes the latest requirements.
#[allow(clippy::too_many_arguments)]
pub(super) fn released(
    w: &mut Workspace,
    stand: &Overlord,
    root: &Path,
    shell: Value,
    agent: &dyn Fn(&str) -> Value,
    name: &str,
    revised: &Value,
    intent: &str,
) {
    use std::fs;
    let grant = format!("{name}-grant");
    let run = || super::worker_ended_test::pass_raw(w, name);
    let cwd = root.join("slots/1");
    let tree = cwd.join("tree");
    assert!(run().status.success());
    assert!(
        w.show()["grants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["id"] == grant && g["revoked_at"].is_string())
    );
    assert!(!run().status.success(), "the old claim is gone");
    assert_eq!(&w.basis(), revised);
    assert!(
        w.show()["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == TASK && t["session"] == STARTER)
    );
    assert!(!w.credential(name).exists());
    w.stop();
    stand.set(vec![shell]);
    fs::write(root.join("resume-enabled"), "").unwrap();
    fs::write(root.join("seat-enabled"), "").unwrap();
    w.start();
    w.apply(
        "on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Next","expected":0}),
    );
    let next = until("next automatic seat", || stand.posts(201).get(1).cloned());
    assert_eq!(next["sent"]["cwd"], json!(cwd));
    let replacement = until("replacement worker entry", || {
        stand.posts(200).into_iter().find_map(|p| {
            let text = p["text"].as_str()?;
            (text.contains(" worker enter ar-") && !text.ends_with(name))
                .then(|| text.split_whitespace().last().unwrap().to_owned())
        })
    });
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    stand.set(vec![agent("replacement")]);
    until("automatic assignment", || {
        w.credential(&replacement).exists().then_some(())
    });
    w.apply(
        "next-take",
        &replacement,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    assert_eq!(
        w.show()["journal"]["tasks"][0]["revisions"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["requirements"],
        intent
    );
    // Exactly one other worker started: one window besides the displaced one, one new entry.
    assert_eq!(stand.posts(201).len(), 2);
    let entered: std::collections::BTreeSet<String> = stand
        .posts(200)
        .iter()
        .filter_map(|p| p["text"].as_str())
        .filter(|t| t.contains(" worker enter ar-") && !t.ends_with(name))
        .map(|t| t.split_whitespace().last().unwrap().to_owned())
        .collect();
    assert_eq!(entered.len(), 1, "{entered:?}");
}
