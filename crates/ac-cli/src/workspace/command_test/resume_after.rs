use super::*;
#[path = "resume_after_holds.rs"]
mod holds;
#[path = "resume_after_saved.rs"]
#[rustfmt::skip]
mod saved;
pub(super) struct Pair {
    pub composer: String,
    pub draft: String,
    pub draft_sortie: Value,
    pub composer_sortie: Value,
}
fn take(task: &str, expected: Value) -> Value {
    json!({"operation":"take","task":task,"expected":expected})
}
pub(super) fn wait(
    w: &Workspace,
    task: &str,
    sortie: &Value,
    after: Value,
    uncertain: bool,
) -> Value {
    json!({"operation":"wait","task":task,"expected":w.basis_for(task),"sortie":sortie,
        "reason":"The draft client needs the composer's recovery code on main",
        "resume_when":"ws-main-1219-composer is accepted","uncertain":uncertain,"after":after})
}
fn blocked(w: &Workspace, task: &str) -> Value {
    w.show()["home"]["blocked"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["task"] == task)
        .cloned()
        .unwrap_or(Value::Null)
}
fn turn(w: &Workspace, task: &str) -> Value {
    w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["pulse"]["turns"].as_array().unwrap())
        .find(|t| t["task"] == task)
        .cloned()
        .unwrap_or(Value::Null)
}
fn report(w: &Workspace, task: &str, sortie: &Value) -> Value {
    json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":"Draft client done","evidence":[{"reference":"fixture","observation":"Done"}]})
}
fn goal_row(w: &Workspace, task: &str) -> Value {
    w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|row| row["task"] == task)
        .unwrap()
        .clone()
}
fn standing(w: &Workspace, task: &str) -> String {
    goal_row(w, task)["standing"].as_str().unwrap().to_owned()
}
pub(super) fn pair(w: &Workspace) -> Pair {
    let main = start(w);
    let mission = w.apply("goal", "worker-a", interpret(w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut ids = Vec::new();
    for key in ["composer", "draft-transition"] {
        ids.push(
            w.apply(key, "worker-a", work(w, &main, &mission))["result"]["object"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let (composer, draft) = (ids[0].clone(), ids[1].clone());
    let composer_sortie = w.apply(
        "take-composer",
        "worker-a",
        take(&composer, w.basis_for(&composer)),
    )["result"]["key"]
        .clone();
    let draft_sortie =
        w.apply("take-draft", "worker-a", take(&draft, w.basis_for(&draft)))["result"]["key"]
            .clone();
    Pair {
        composer,
        draft,
        draft_sortie,
        composer_sortie,
    }
}
pub(super) fn accept(w: &Workspace, task: &str, sortie: &Value, key: &str) {
    w.apply(&format!("{key}-judge"),"commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["assess"],"source":w.show()["comments"][0]["source"],"reason":"The named consumer judges this task."}));
    w.apply(&format!("{key}-report"),"worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":"Recovery code delivered.","evidence":[{"reference":"fixture","observation":"Delivered."}]}));
    w.apply(&format!("{key}-accept"),"worker-b",json!({"operation":"assess","task":task,"expected":w.basis_for(task),"report":format!("ws-{key}-report"),"verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: The draft client lacks recovery code.\nRuled out by reading the delivered code."}]}));
}
fn wake(w: &Workspace, stand: &crate::overlord::Overlord, actor: &str) -> Value {
    let root = w.directory.path();
    let output = w
        .wake_command(
            stand,
            &w.endpoint,
            &root.join(format!("wake-{actor}")),
            actor,
            root,
            "claude",
            root,
        )
        .env("AC_SLOT_COUNT", "1")
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn refuse(w: &Workspace, key: &str, actor: &str, command: Value, reason: &str) {
    let before = w.show()["journal"]["tasks"].clone();
    let output = w.command(key, actor, command).output().unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    assert!(
        !output.status.success() && text.contains(reason),
        "{key}: {text}"
    );
    assert_eq!(
        before,
        w.show()["journal"]["tasks"],
        "{key} changed the journal"
    );
}
fn company(w: &Workspace, key: &str, session: &str) {
    w.apply(key,"commander",json!({"operation":"grant","session":session,"scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member may take ready work."}));
}
#[test]
fn a_released_wait_passes_to_exactly_one_member_and_nothing_else_releases_it() {
    let mut w = Workspace::new();
    let stand = crate::overlord::Overlord::start(&w, vec![]);
    crate::seat_loop::enable(&w);
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.reject(
        "uncertain-after",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), true),
    );
    w.reject(
        "self-after",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([draft]), false),
    );
    w.reject(
        "missing-after",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(["no-such-task"]), false),
    );
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    let view = w.show();
    let recorded = &view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == draft)
        .unwrap()["reports"][0]["after"];
    assert_eq!(recorded, &json!([{"task":composer,"revision":1}]));
    w.reject(
        "cycle",
        "worker-a",
        wait(&w, composer, &p.composer_sortie, json!([draft]), false),
    );
    assert_eq!(
        standing(&w, draft),
        "Waits for Repair the observed journey · Running"
    );
    refuse(
        &w,
        "held-report",
        "worker-a",
        report(&w, draft, &p.draft_sortie),
        "holds its sortie until",
    );
    company(&w, "standing-b", "worker-b");
    w.apply("register-c","commander",json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-worker-c","label":"worker-c"}));
    w.issue_key("worker-c");
    w.apply("draft-only-c","commander",json!({"operation":"grant","session":"worker-c","scope":{"kind":"target","key":format!("task:{draft}")},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Approved for this one task."}));
    let held = w.basis_for(draft);
    refuse(
        &w,
        "early-take",
        "worker-b",
        take(draft, held.clone()),
        "resumes only when its latest wait names prerequisite tasks",
    );
    w.apply(
        "unrelated",
        "commander",
        json!({"operation":"comment","thread":draft,"body":"Unrelated note"}),
    );
    let note = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "unrelated")
        .unwrap()
        .clone();
    w.apply("read-note", "worker-b", json!({"operation":"acknowledge","thread":draft,"comment":"unrelated","digest":note["source"]["snapshot"]}));
    w.reject("comment-take", "worker-b", take(draft, held.clone()));
    let restart = json!({"operation":"assign","thread":draft,"generation":thread(&w,draft)["generation"],"expected":held,"session":"worker-b","reason":"Resume after answer","resume_report":"ws-draft-wait","resume_trigger":"unrelated"});
    w.reject("comment-restart", "worker-a", restart);
    assert_eq!(wake(&w, &stand, "worker-b")["ready"], 0);
    w.apply("reassign-composer","worker-a",json!({"operation":"assign","thread":composer,"generation":thread(&w,composer)["generation"],"expected":w.basis_for(composer),"session":"worker-a","reason":"The same member starts again"}));
    assert_eq!(w.basis_for(composer)["revision"], 2);
    assert_eq!(
        standing(&w, draft),
        "Waits for Repair the observed journey · Ready"
    );
    let retaken = w.apply(
        "retake-composer",
        "worker-a",
        take(composer, w.basis_for(composer)),
    );
    w.apply("composer-judge","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{composer}")},"capabilities":["assess"],"source":w.show()["comments"][0]["source"],"reason":"The named consumer judges this task."}));
    w.apply(
        "composer-done-report",
        "worker-a",
        report(&w, composer, &retaken["result"]["key"]),
    );
    assert_eq!(
        blocked(&w, draft)["who"],
        "worker-b",
        "the prerequisite's judge moves next"
    );
    assert_eq!(turn(&w, draft)["who"], "worker-b");
    w.apply(
        "composer-ask",
        "worker-a",
        question(&w, composer, "commander"),
    );
    assert_eq!(blocked(&w, draft)["who"], "commander");
    assert_eq!(turn(&w, draft)["who"], "commander");
    w.apply("composer-decide","commander",json!({"operation":"answer","thread":composer,"question":"composer-ask","basis":thread(&w,composer)["basis"],"body":"Whole first use"}));
    w.apply("composer-done-accept","worker-b",json!({"operation":"assess","task":composer,"expected":w.basis_for(composer),"report":"ws-composer-done-report","verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: The draft client lacks recovery code.\nRuled out by reading the delivered code."}]}));
    assert_eq!(
        standing(&w, draft),
        "Prerequisites accepted · any member resumes it"
    );
    assert!(
        blocked(&w, draft).is_null(),
        "a released wait is pickup, not blocked"
    );
    let pickup = turn(&w, draft);
    assert_eq!(pickup["pickup"], true, "{pickup}");
    assert!(pickup["who"].is_null(), "{pickup}");
    assert_eq!(
        pickup["step"],
        "Prerequisites accepted · any member resumes it"
    );
    assert_eq!(wake(&w, &stand, "worker-b")["ready"], 1);
    refuse(
        &w,
        "draft-only-take",
        "worker-c",
        take(draft, held.clone()),
        "lacks authority, routing",
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let route: (Option<String>, Option<String>) = db
        .query_row(
            "SELECT session,route_role FROM workspace_threads WHERE id=?1",
            [draft],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    db.execute(
        "UPDATE workspace_threads SET session=NULL,route_role=NULL WHERE id=?1",
        [draft],
    )
    .unwrap();
    refuse(
        &w,
        "unrouted-take",
        "worker-c",
        take(draft, held.clone()),
        "lacks authority, routing",
    );
    db.execute(
        "UPDATE workspace_threads SET session=?2,route_role=?3 WHERE id=?1",
        rusqlite::params![draft, route.0, route.1],
    )
    .unwrap();
    w.apply("ask", "worker-a", question(&w, draft, "commander"));
    assert_eq!(wake(&w, &stand, "worker-b")["ready"], 0);
    refuse(
        &w,
        "undecided-take",
        "worker-b",
        take(draft, held.clone()),
        "needs its answer before the task can proceed",
    );
    w.apply("read-note-a", "worker-a", json!({"operation":"acknowledge","thread":draft,"comment":"unrelated","digest":note["source"]["snapshot"]}));
    refuse(
        &w,
        "undecided-report",
        "worker-a",
        report(&w, draft, &p.draft_sortie),
        "needs its answer before the task can proceed",
    );
    w.apply("decide","commander",json!({"operation":"answer","thread":draft,"question":"ask","basis":thread(&w,draft)["basis"],"body":"Whole first use"}));
    assert_eq!(wake(&w, &stand, "worker-b")["ready"], 1);
    let won = w.apply("resume-b", "worker-b", take(draft, held.clone()));
    w.reject("resume-a", "worker-a", take(draft, held.clone()));
    assert_eq!(w.apply("resume-b", "worker-b", take(draft, held)), won);
    assert_eq!(thread(&w, draft)["session"], "worker-b");
    let resumed = w.basis_for(draft);
    assert_eq!(resumed["generation"], 2);
    w.reject(
        "stale-report",
        "worker-a",
        report(&w, draft, &p.draft_sortie),
    );
    w.apply(
        "wait-after-acceptance",
        "worker-b",
        wait(&w, draft, &won["result"]["key"], json!([composer]), false),
    );
    w.stop();
    w.start();
    assert_eq!(wake(&w, &stand, "worker-b")["ready"], 1);
    let again = w.apply("resume-again", "worker-b", take(draft, w.basis_for(draft)));
    assert_eq!(wake(&w, &stand, "worker-b")["ready"], 0);
    w.apply(
        "resumed-report",
        "worker-b",
        report(&w, draft, &again["result"]["key"]),
    );
}
#[test]
#[rustfmt::skip]
fn a_handback_returns_ready_once_and_the_second_handback_waits_for_main() {
    let w = Workspace::new(); w.open(); let task = "ws-request-task";
    let take = |key: &str, who: &str| w.apply(key, who, json!({"operation":"take","task":task,"expected":w.basis_for(task)}))["result"]["key"].clone();
    let wait = |key: &str, who: &str, sortie: &Value| w.apply(key, who, json!({"operation":"wait","task":task,"expected":w.basis_for(task),"sortie":sortie,"reason":"Unrecorded handoff","resume_when":"Another member takes it","uncertain":false}));
    let first = take("first-take", "worker-a"); let handed = wait("first-wait", "worker-a", &first);
    assert_eq!(handed["result"]["state"]["phase"], "ready", "{handed}"); assert_eq!(wait("first-wait", "worker-a", &first), handed, "replay is not a second handback");
    let view = w.show(); let task_row = &view["journal"]["tasks"][0];
    assert_eq!(task_row["reports"].as_array().unwrap().len(), 1);
    assert_eq!(task_row["reports"][0]["outcome"], "returned"); assert_eq!(task_row["latest_report"], Value::Null);
    assert!(view["comments"].as_array().unwrap().iter().all(|c| !c["body"].as_str().unwrap_or("").starts_with("Waiting task")));
    assert_eq!(thread(&w, task)["session"], Value::Null);
    let second = take("second-take", "worker-b"); let held = wait("second-wait", "worker-b", &second);
    assert_eq!(held["result"]["state"]["phase"], "waiting");
    let view = w.show(); let task_row = &view["journal"]["tasks"][0];
    assert_eq!(task_row["latest_report"], "ws-second-wait"); assert_eq!(task_row["reports"][1]["outcome"], "waiting");
    assert!(view["comments"].as_array().unwrap().iter().any(|c| c["body"].as_str().unwrap_or("").starts_with("Waiting task")));
    w.reject("third-take", "worker-a", json!({"operation":"take","task":task,"expected":w.basis_for(task)}));
}
#[test]
#[rustfmt::skip]
fn another_member_takes_a_handback_and_a_reported_result_cannot_be_erased() {
    let w = Workspace::new(); w.open(); let task = "ws-request-task";
    let first = w.apply("same-first","worker-a",json!({"operation":"take","task":task,"expected":w.basis_for(task)}))["result"]["key"].clone(); w.apply("same-return", "worker-a", wait(&w, task, &first, json!(null), false));
    w.reject("same-second", "worker-a", json!({"operation":"take","task":task,"expected":w.basis_for(task)}));
    let second = w.apply("second-take","worker-b",json!({"operation":"take","task":task,"expected":w.basis_for(task)}))["result"]["key"].clone(); assert_ne!(first, second);
    let held = w.apply("second-wait", "worker-b", wait(&w, task, &second, json!(null), false));
    assert_eq!(held["result"]["state"]["phase"], "waiting");
    let w = Workspace::new(); w.open(); let sortie = w.apply("report-take", "worker-a", take(task, w.basis_for(task)))["result"]["key"].clone(); w.apply("uncertain", "worker-a", wait(&w, task, &sortie, json!(null), true));
    w.apply("delivered", "worker-a", json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":"Delivered","commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]})); let before = w.show()["journal"]["tasks"][0].clone();
    w.reject("erase-report", "worker-a", wait(&w, task, &sortie, json!(null), false));
    let after = w.show()["journal"]["tasks"][0].clone();
    assert_eq!(after["state"], before["state"]); assert_eq!(after["latest_report"], before["latest_report"]); assert_eq!(after["reports"], before["reports"]);
}
#[test]
#[rustfmt::skip]
fn an_own_question_wait_records_the_question_and_only_its_answer_or_closure_restarts_it() {
    let w = Workspace::new(); w.open(); let task = "ws-request-task";
    let row = || w.show()["journal"]["tasks"].as_array().unwrap().iter().find(|t| t["id"] == task).unwrap().clone();
    let take = |key: &str| w.apply(key, "worker-a", json!({"operation":"take","task":task,"expected":w.basis_for(task)}))["result"]["key"].clone();
    let sortie = take("take-1"); w.apply("other", "commander", json!({"operation":"open","title":"Other","body":"Other","requirements":"1. Check it","session":"worker-b","consumer":"commander"}));
    let mut foreign = question(&w, task, "commander"); foreign["affects"] = json!([{"kind":"task","id":"ws-other-task"}]); w.reject("foreign-question", "worker-a", foreign.clone());
    w.apply("other-take", "worker-b", json!({"operation":"take","task":"ws-other-task","expected":w.basis_for("ws-other-task")})); w.apply("manage-b", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["manage"],"source":w.show()["comments"][0]["source"],"reason":"Manager asking across tasks"})); w.apply("broad", "worker-b", foreign);
    let mut narrow = question(&w, task, "commander"); narrow["supersedes"] = json!("broad"); w.reject("worker-narrow", "worker-a", narrow.clone()); assert_eq!(w.show()["goals"][0]["work"].as_array().unwrap().iter().find(|t| t["task"] == "ws-other-task").unwrap()["undecided"], true); w.apply("manager-narrow", "worker-b", narrow); w.apply("withdraw-narrow", "commander", json!({"operation":"withdraw_question","thread":task,"question":"manager-narrow","reason":"Proceed"})); assert_eq!(w.show()["goals"][0]["work"].as_array().unwrap().iter().find(|t| t["task"] == "ws-other-task").unwrap()["undecided"], false);
    let asked = w.apply("ask-1", "worker-a", question(&w, task, "commander"))["result"].clone(); let held = w.apply("wait-1", "worker-a", wait(&w, task, &sortie, json!(null), false));
    assert_eq!(held["result"]["state"]["phase"], "waiting");
    assert_eq!(row()["reports"][0]["question"], "ask-1");
    w.apply("note", "commander", json!({"operation":"comment","thread":task,"body":"A note"}));
    let assign = |report: &str, trigger: &str, session: Value| json!({"operation":"assign","thread":task,"generation":thread(&w, task)["generation"],"expected":w.basis_for(task),"session":session,"reason":"Resume","resume_report":report,"resume_trigger":trigger});
    w.reject("note-restart", "commander", assign("ws-wait-1", "note", json!("worker-b")));
    w.apply("reply-1", "commander", json!({"operation":"answer","thread":task,"question":"ask-1","basis":asked["response_basis"],"body":"Installation"}));
    w.apply("answer-restart", "commander", assign("ws-wait-1", "reply-1", json!("worker-a")));
    assert_eq!(row()["state"]["phase"], "ready");
    let sortie = take("take-2");
    w.apply("ask-2", "worker-a", question(&w, task, "commander")); w.apply("wait-2", "worker-a", wait(&w, task, &sortie, json!(null), false));
    w.apply("withdraw", "commander", json!({"operation":"withdraw_question","thread":task,"question":"ask-2","reason":"No longer needed"}));
    w.apply("closed-restart", "commander", assign("ws-wait-2", "question-closed:ask-2", json!("worker-a")));
    assert_eq!(row()["state"]["phase"], "ready");
}
#[test]
#[rustfmt::skip]
fn a_question_answer_does_not_lift_an_unmet_after_hold() {
    let w = Workspace::new(); w.open(); let task = "ws-request-task";
    w.apply("p","commander",json!({"operation":"open","title":"P","body":"P","requirements":"1. Check it","session":"worker-b","consumer":"commander"}));
    let sortie = w.apply("take","worker-a",json!({"operation":"take","task":task,"expected":w.basis_for(task)}))["result"]["key"].clone();
    let asked = w.apply("ask","worker-a",question(&w,task,"commander"))["result"].clone();
    w.apply("wait","worker-a",wait(&w,task,&sortie,json!(["ws-p-task"]),false)); w.apply("reply","commander",json!({"operation":"answer","thread":task,"question":"ask","basis":asked["response_basis"],"body":"Installation"}));
    let assign = json!({"operation":"assign","thread":task,"generation":thread(&w,task)["generation"],"expected":w.basis_for(task),"session":"worker-a","reason":"Resume","resume_report":"ws-wait","resume_trigger":"reply"});
    w.reject("blocked","commander",assign);
}
#[test]
#[rustfmt::skip]
fn an_uncertain_question_wait_stays_with_main() {
    let w = Workspace::new(); w.open(); let task = "ws-request-task"; let sortie = w.apply("take","worker-a",json!({"operation":"take","task":task,"expected":w.basis_for(task)}))["result"]["key"].clone();
    let asked = w.apply("ask","worker-a",question(&w,task,"worker-b"))["result"].clone();
    let held = w.apply("wait","worker-a",wait(&w,task,&sortie,json!(null),true));
    assert_eq!(held["result"]["state"]["phase"], "waiting");
    assert!(w.show()["journal"]["tasks"][0]["reports"][0]["question"].is_null());
    w.apply("reply","worker-b",json!({"operation":"answer","thread":task,"question":"ask","basis":asked["response_basis"],"body":"Installation"}));
    let assign = json!({"operation":"assign","thread":task,"generation":thread(&w,task)["generation"],"expected":w.basis_for(task),"session":"worker-a","reason":"Resume","resume_report":"ws-wait","resume_trigger":"reply"});
    w.reject("uncertain-restart","commander",assign);
}
#[test]
#[rustfmt::skip]
fn a_side_thread_question_about_a_task_records_its_wait_and_blocks_selection() {
    let w = Workspace::new(); w.open(); let task = "ws-request-task";
    let side = w.apply("side","commander",json!({"operation":"discuss","target":{"kind":"task","id":task},"body":"Aside.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("side-ask","commander",question(&w,&side,"worker-a"));
    let row = w.show_as("worker-a")["selection"].as_array().unwrap().iter().find(|r| r["task"]==task).unwrap().clone();
    assert_eq!(row["candidate"], false, "{row}"); assert!(row["blocked"].as_array().unwrap().iter().any(|b| b["code"]=="predecessor" || b["code"]=="question"), "{row}");
    w.apply("side-answer","worker-a",json!({"operation":"answer","thread":side,"question":"side-ask","basis":thread(&w,&side)["basis"],"body":"Installation"})); let sortie = w.apply("take","worker-a",json!({"operation":"take","task":task,"expected":w.basis_for(task)}))["result"]["key"].clone();
    w.apply("worker-ask","worker-a",question(&w,&side,"commander")); let held = w.apply("wait","worker-a",json!({"operation":"wait","task":task,"expected":w.basis_for(task),"sortie":sortie,"reason":"Need answer","resume_when":"Answered","uncertain":false}));
    assert_eq!(held["result"]["state"]["phase"], "waiting", "{held}"); assert_eq!(w.show()["journal"]["tasks"][0]["reports"][0]["question"], "worker-ask", "{held}");
}
