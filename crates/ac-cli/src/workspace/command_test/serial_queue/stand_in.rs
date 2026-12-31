use super::*;

const GROK: &str = "grok-bot-remote";

fn seat_version(w: &Workspace) -> u64 {
    rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM workspace_settings WHERE key='seat_loop_version'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map(|v| v.max(0) as u64)
        .unwrap_or(0)
}

#[test]
fn a_stand_in_without_main_drives_a_routine_task_through_the_queue_and_installs_it() {
    let (mut q, _) = Queue::single(&[], "none");
    let root = q.root.clone();
    let repo = q.repo.clone();
    let git = |args: &[&str]| git(&repo, args);
    let source = q.w.show()["comments"][0]["source"].clone();
    q.w.apply(
        "vacate",
        "commander",
        json!({"operation":"revoke_commission","commission":"builtin-commission","reason":"No main for the stand-in trial"}),
    );
    q.w.apply(
        "register-grok",
        "commander",
        json!({"operation":"register","session":GROK,"engine":"grok","provider_session":"grok-queue-fixture","label":"Grok Bot"}),
    );
    q.w.issue_key(GROK);
    q.w.apply(
        "grant-officer",
        "commander",
        json!({"operation":"grant","session":GROK,"scope":{"kind":"company"},"capabilities":["stand_in","create","work","assess","publish"],"source":source,"reason":"Stand-in queue trial"}),
    );
    q.w.apply(
        "manage-queue",
        "commander",
        json!({"operation":"grant","session":GROK,"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Manage installation"}),
    );
    q.w.apply(
        "unlock",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"Stand-in queue trial","expected":seat_version(&q.w),
            "stand_in_wakes":4,"stand_in_quiet_minutes":0,"stand_in_unlock":"grant-officer"}),
    );

    let tree = root.join("deliver-standin");
    git(&[
        "worktree",
        "add",
        "-qb",
        "standin-change",
        tree.to_str().unwrap(),
        "main",
    ]);
    std::fs::write(tree.join("standin-file"), "stand-in").unwrap();
    git(&["-C", tree.to_str().unwrap(), "add", "standin-file"]);
    git(&[
        "-C",
        tree.to_str().unwrap(),
        "commit",
        "-qm",
        "stand-in change",
    ]);
    let output = std::process::Command::new("git")
        .current_dir(&tree)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let commit = String::from_utf8(output.stdout).unwrap().trim().to_owned();
    git(&["worktree", "remove", tree.to_str().unwrap()]);

    let thread = q.w.apply(
        "thread",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Please land the disposable change","session":null}),
    )["result"]["thread"].as_str().unwrap().to_owned();
    q.w.apply(
        "words",
        "commander",
        json!({"operation":"comment","thread":thread,"body":"Please land a routine change and report the result."}),
    );
    let digest = q.w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "words")
        .unwrap()["source"]["snapshot"]
        .as_str()
        .unwrap()
        .to_owned();
    q.w.apply(
        "wake",
        GROK,
        json!({"operation":"wake","thread":thread,"comment":"words","digest":digest}),
    );
    let basis = crate::conversation::thread(&q.w, &thread)["basis"].clone();
    let made = q.w.apply(
        "open-work",
        GROK,
        json!({"operation":"work","thread":thread,"basis":basis,
            "mission":"ws-request-mission","mission_revision":1,
            "title":"Stand-in queued routine change",
            "requirements":"1. Counterexample: Nothing changes.\n2. The disposable file changes.",
            "consumer":"worker-b","session":"worker-a","repository":"ac","in_reply_to":"words","wake_key":"wake"}),
    );
    let task = made["result"]["object"].as_str().unwrap().to_owned();
    let expected = q.w.basis_for(&task);
    let taken = q.w.apply(
        "take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    q.w.apply(
        "report",
        "worker-a",
        json!({"operation":"report","task":task,"expected":q.w.basis_for(&task),"sortie":sortie,
            "summary":"The disposable change is done.","commit":commit,
            "gate":{"status":"pass","observation":"Verified locally"},
            "evidence":[{"reference":"ac:queue","observation":"routine"}]}),
    );
    let report = q.w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["latest_report"]
        .as_str()
        .unwrap()
        .to_owned();
    q.restart();
    let lane = q.integration("standin", &commit, 7);
    q.expose(&lane, &json!([lane.ready()]));
    q.ci(&lane, "in_progress", Value::Null);
    let review = helpers::review(&q.w, &task, &lane.head, None);
    q.w.apply(
        "standin-pass",
        GROK,
        json!({"operation":"comment","landing_review":true,"thread":task,"report":report,
            "body":json!({"review":review,"verdict":"pass"}).to_string()}),
    );
    q.verify(&lane);
    q.wait("merge request", || q.sent().is_some());
    assert_eq!(q.sent().as_deref(), Some(lane.head.as_str()));
    q.wait("install fence", || {
        q.exists("SELECT 1 FROM landing_install_fence")
    });
    q.w.reject(
        "revoke-during-install",
        "commander",
        json!({"operation":"revoke","grant":"grant-officer","reason":"No."}),
    );
    let revoke = json!({"operation":"revoke","grant":"manage-queue","reason":"Return queue duty."});
    q.w.reject("remove-queue-duty", "commander", revoke.clone());
    q.w.apply(
        "backup",
        "commander",
        json!({"operation":"grant","session":GROK,
        "scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["manage"],
        "source":source,"reason":"Manage just this installation"}),
    );
    q.w.apply("return-company", "commander", revoke);
    let revoke = json!({"operation":"revoke","grant":"backup","reason":"Return task duty."});
    q.w.reject("remove-task-duty", "commander", revoke.clone());
    q.w.reject(
        "lock-during-install",
        "commander",
        json!({"operation":"seat_loop","enabled":false,"skip":[],"reason":"No.",
            "expected":seat_version(&q.w),"stand_in_lock":"grant-officer"}),
    );
    let source = q.w.show()["comments"][0]["source"].clone();
    q.w.reject(
        "main-during-install",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},
            "capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"No."}),
    );
    q.merged(&lane);
    q.installed();
    q.w.apply(
        "standin-assess",
        GROK,
        json!({"operation":"assess","task":task,"expected":q.w.basis_for(&task),"report":report,"verdict":"accept",
            "summary":"The stand-in verified the installed result against the commander's words.",
            "evidence":[{"reference":"installed result","observation":"Counterexample: Nothing changes.\nRuled out by the installed disposable file and the merged revision."}]}),
    );
    let view = q.w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    assert_eq!(row["state"]["phase"], "accepted");
    assert_eq!(
        row["assessments"].as_array().unwrap().last().unwrap()["consumer"],
        GROK
    );
    q.w.apply(
        "handover",
        GROK,
        json!({"operation":"comment","thread":thread,"body":"Installed and verified; the result is ready.",
            "in_reply_to":"words","reply_digest":digest,"wake_key":"wake","outcome":"handed_over"}),
    );
    let view = q.w.show();
    let latest = &view["main_brief"]["officer"]["latest"];
    assert_eq!(latest["settled"], true);
    assert_eq!(latest["reply"]["actor"], GROK);
    let reply = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == latest["reply"]["comment"])
        .unwrap();
    assert_eq!(
        reply["body"],
        "Installed and verified; the result is ready."
    );
    assert!(
        view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == task && t["state"]["phase"] == "accepted")
    );
    assert!(q.repo.join("standin-file").exists());
    q.w.apply("end-queue-duty", "commander", revoke);
}
