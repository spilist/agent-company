use super::*;

pub(super) struct Pair {
    pub composer: String,
    pub draft: String,
    pub draft_sortie: Value,
    pub composer_sortie: Value,
}

fn expected(w: &Workspace, task: &str) -> Value {
    thread(w, task)["basis"]["task"]["expected"].clone()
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
    json!({"operation":"wait","task":task,"expected":expected(w, task),"sortie":sortie,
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
    json!({"operation":"report","task":task,"expected":expected(w,task),"sortie":sortie,"summary":"Draft client done","evidence":[{"reference":"fixture","observation":"Done"}]})
}

fn standing(w: &Workspace, task: &str) -> String {
    w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|row| row["task"] == task)
        .unwrap()["standing"]
        .as_str()
        .unwrap()
        .to_owned()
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
        take(&composer, expected(w, &composer)),
    )["result"]["key"]
        .clone();
    let draft_sortie =
        w.apply("take-draft", "worker-a", take(&draft, expected(w, &draft)))["result"]["key"]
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
    w.apply(&format!("{key}-report"),"worker-a",json!({"operation":"report","task":task,"expected":expected(w,task),"sortie":sortie,"summary":"Recovery code delivered.","evidence":[{"reference":"fixture","observation":"Delivered."}]}));
    w.apply(&format!("{key}-accept"),"worker-b",json!({"operation":"assess","task":task,"expected":expected(w,task),"report":format!("ws-{key}-report"),"verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: The draft client lacks recovery code.\nRuled out by reading the delivered code."}]}));
}

fn wake(w: &Workspace, actor: &str) -> Value {
    let root = w.directory.path();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(root.join(format!("wake-{actor}")))
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .arg(root)
        .arg("claude")
        .env("AC_SLOTS", root.join("slots"))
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
    let w = Workspace::new();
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
        format!("Waits for {composer} · Running")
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
    assert!(
        std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg("worker-c")
            .status()
            .unwrap()
            .success()
    );
    w.apply("draft-only-c","commander",json!({"operation":"grant","session":"worker-c","scope":{"kind":"target","key":format!("task:{draft}")},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Approved for this one task."}));
    let held = expected(&w, draft);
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

    w.apply("composer-judge","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{composer}")},"capabilities":["assess"],"source":w.show()["comments"][0]["source"],"reason":"The named consumer judges this task."}));
    w.apply(
        "composer-done-report",
        "worker-a",
        report(&w, composer, &p.composer_sortie),
    );
    assert_eq!(
        blocked(&w, draft)["who"],
        "worker-b",
        "the prerequisite's judge moves next"
    );
    assert_eq!(turn(&w, draft)["who"], "worker-b");
    w.apply("composer-done-accept","worker-b",json!({"operation":"assess","task":composer,"expected":expected(&w,composer),"report":"ws-composer-done-report","verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: The draft client lacks recovery code.\nRuled out by reading the delivered code."}]}));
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
    assert_eq!(wake(&w, "worker-b")["ready"], 1);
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
    assert_eq!(wake(&w, "worker-b")["ready"], 0);
    refuse(
        &w,
        "undecided-take",
        "worker-b",
        take(draft, held.clone()),
        "needs its answer before the wait resumes",
    );
    w.apply("read-note-a", "worker-a", json!({"operation":"acknowledge","thread":draft,"comment":"unrelated","digest":note["source"]["snapshot"]}));
    refuse(
        &w,
        "undecided-report",
        "worker-a",
        report(&w, draft, &p.draft_sortie),
        "needs its answer before the wait resumes",
    );
    w.apply("decide","commander",json!({"operation":"answer","thread":draft,"question":"ask","basis":thread(&w,draft)["basis"],"body":"Whole first use"}));
    assert_eq!(wake(&w, "worker-b")["ready"], 1);

    let won = w.apply("resume-b", "worker-b", take(draft, held.clone()));
    w.reject("resume-a", "worker-a", take(draft, held.clone()));
    assert_eq!(w.apply("resume-b", "worker-b", take(draft, held)), won);
    assert_eq!(thread(&w, draft)["session"], "worker-b");
    let resumed = expected(&w, draft);
    assert_eq!(resumed["generation"], 2);
    w.reject(
        "stale-report",
        "worker-a",
        report(&w, draft, &p.draft_sortie),
    );
    w.apply(
        "resumed-report",
        "worker-b",
        report(&w, draft, &won["result"]["key"]),
    );
}

#[test]
fn a_prerequisite_revised_after_the_wait_holds_it_for_main() {
    let w = Workspace::new();
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    company(&w, "standing-b", "worker-b");
    w.apply(
        "composer-unsure",
        "worker-a",
        wait(&w, composer, &p.composer_sortie, json!(null), true),
    );
    assert_eq!(standing(&w, composer), "Uncertain wait · main decides");
    assert_eq!(
        blocked(&w, composer)["reason"],
        "Uncertain wait · main decides"
    );
    w.apply("revise-composer","worker-a",json!({"operation":"revise","task":composer,"expected":expected(&w,composer),"title":"Composer without recovery","requirements":"Ship the composer without draft recovery.","consumer":"worker-b","reason":"Scope changed"}));
    let retaken = w.apply(
        "retake-composer",
        "worker-a",
        take(composer, expected(&w, composer)),
    )["result"]["key"]
        .clone();
    accept(&w, composer, &retaken, "composer-v2");
    assert_eq!(
        standing(&w, draft),
        format!("{composer} revised since the wait · main decides").replacen(
            &composer[..1],
            &composer[..1].to_uppercase(),
            1
        )
    );
    w.reject("revised-take", "worker-b", take(draft, expected(&w, draft)));
    assert_eq!(wake(&w, "worker-b")["ready"], 0);
    refuse(
        &w,
        "revised-report",
        "worker-a",
        report(&w, draft, &p.draft_sortie),
        "holds its sortie until",
    );
    let home = blocked(&w, draft);
    assert!(
        home["reason"]
            .as_str()
            .unwrap()
            .contains("revised since the wait · main decides"),
        "{home}"
    );
    assert_eq!(home["who"], "worker-a", "main decides: {home}");
    w.apply(
        "prose-rewait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(null), false),
    );
    refuse(
        &w,
        "prose-report",
        "worker-a",
        report(&w, draft, &p.draft_sortie),
        "holds its sortie until",
    );
}

#[test]
fn restart_and_acceptance_in_either_order_resume_the_wait_once() {
    for accepted_first in [false, true] {
        let mut w = Workspace::new();
        let p = pair(&w);
        let (composer, draft) = (p.composer.clone(), p.draft.clone());
        company(&w, "standing-b", "worker-b");
        if accepted_first {
            accept(&w, &composer, &p.composer_sortie, "composer-done");
        }
        w.apply(
            "draft-wait",
            "worker-a",
            wait(&w, &draft, &p.draft_sortie, json!([composer]), false),
        );
        w.stop();
        w.start();
        if !accepted_first {
            w.reject(
                "before-acceptance",
                "worker-b",
                take(&draft, expected(&w, &draft)),
            );
            assert_eq!(wake(&w, "worker-b")["ready"], 0);
            accept(&w, &composer, &p.composer_sortie, "composer-done");
        }
        let found = wake(&w, "worker-b");
        assert_eq!(
            (found["act"].as_str(), found["ready"].as_u64()),
            (Some("no_cli"), Some(1)),
            "{found}"
        );
        let basis = expected(&w, &draft);
        w.apply("first", "worker-b", take(&draft, basis.clone()));
        w.reject("second", "worker-a", take(&draft, basis));
        assert_eq!(wake(&w, "worker-a")["ready"], 0);
        let task = w.show()["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == draft)
            .unwrap()
            .clone();
        assert_eq!(
            task["sorties"].as_array().unwrap().len(),
            2,
            "accepted_first={accepted_first}"
        );
        assert_eq!(task["state"]["phase"], "running");
    }
}

#[test]
fn a_message_does_not_restart_a_prose_wait_over_an_earlier_hold() {
    let w = Workspace::new();
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    w.apply(
        "prose-rewait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(null), false),
    );
    let step = format!("Waits for {composer} · Running");
    assert_eq!(standing(&w, draft), step);
    let row = w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|row| row["task"] == draft)
        .unwrap()
        .clone();
    assert_eq!(
        row["why"],
        step.as_str(),
        "the earlier hold stays the reason: {row}"
    );
    company(&w, "standing-b", "worker-b");
    // A commander message after the prose wait would restart a prose wait, but the earlier hold
    // is released by the composer's acceptance alone; the restart's revision would clear it.
    w.apply(
        "go-on",
        "commander",
        json!({"operation":"comment","thread":draft,"body":"Please continue"}),
    );
    let restart = json!({"operation":"assign","thread":draft,"generation":thread(&w,draft)["generation"],"expected":expected(&w,draft),"session":"worker-b","reason":"Resume after answer","resume_report":"ws-prose-rewait","resume_trigger":"go-on"});
    refuse(
        &w,
        "message-restart",
        "worker-a",
        restart,
        "Waiting report or restart trigger changed",
    );
    // Once the hold is accepted, the prose wait keeps its continuation: main's message restarts it.
    accept(&w, composer, &p.composer_sortie, "composer-done");
    assert_eq!(
        standing(&w, draft),
        "Waits are held with no open prerequisite · main decides"
    );
    let row = w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|row| row["task"] == draft)
        .unwrap()
        .clone();
    assert_eq!(
        row["why"], "ws-main-1219-composer is accepted",
        "a released prose wait shows its own reason again: {row}"
    );
    w.apply(
        "go-on-now",
        "commander",
        json!({"operation":"comment","thread":draft,"body":"Composer landed; continue"}),
    );
    w.apply("message-restart-now","worker-a",json!({"operation":"assign","thread":draft,"generation":thread(&w,draft)["generation"],"expected":expected(&w,draft),"session":"worker-b","reason":"Resume after answer","resume_report":"ws-prose-rewait","resume_trigger":"go-on-now"}));
    assert_eq!(thread(&w, draft)["session"], "worker-b");
}

#[test]
fn a_chain_of_waits_names_who_may_assess_its_end_on_pulse_and_home() {
    let w = Workspace::new();
    let main = start(&w);
    let mission = w.apply("goal", "worker-a", interpret(&w, &main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut ids = Vec::new();
    for key in ["chain-c", "chain-b", "chain-a"] {
        let id = w.apply(key, "worker-a", work(&w, &main, &mission))["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned();
        let sortie = w.apply(
            &format!("take-{key}"),
            "worker-a",
            take(&id, expected(&w, &id)),
        )["result"]["key"]
            .clone();
        ids.push((id, sortie));
    }
    let [(c, c_sortie), (b, b_sortie), (a, a_sortie)] = &ids[..] else {
        unreachable!()
    };
    w.apply(
        "b-wait",
        "worker-a",
        wait(&w, b, b_sortie, json!([c]), false),
    );
    w.apply(
        "a-wait",
        "worker-a",
        wait(&w, a, a_sortie, json!([b]), false),
    );
    w.apply("c-judge","commander",json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{c}")},"capabilities":["assess"],"source":w.show()["comments"][0]["source"],"reason":"The named consumer judges this task."}));
    w.apply("c-report", "worker-a", report(&w, c, c_sortie));
    // A waits on B, B waits on C, C is reported to worker-b: worker-b acts for A, not B's worker.
    assert_eq!(standing(&w, a), format!("Waits for {b} · Waiting"));
    assert_eq!(blocked(&w, a)["who"], "worker-b", "{}", blocked(&w, a));
    assert_eq!(turn(&w, a)["who"], "worker-b", "{}", turn(&w, a));
    // Without a reviewer who may assess C now, main finds one; the nominal judge is not named.
    w.apply(
        "c-judge-revoked",
        "commander",
        json!({"operation":"revoke","grant":"c-judge","reason":"Designation cancelled."}),
    );
    assert_eq!(blocked(&w, a)["who"], "worker-a", "{}", blocked(&w, a));
    assert_eq!(turn(&w, a)["who"], "worker-a", "{}", turn(&w, a));
    // A question on B for the commander holds B until answered: the commander acts for A.
    w.apply("b-ask", "worker-a", question(&w, b, "commander"));
    assert_eq!(blocked(&w, a)["who"], "commander", "{}", blocked(&w, a));
    assert_eq!(turn(&w, a)["who"], "commander", "{}", turn(&w, a));
    w.apply("b-decide","commander",json!({"operation":"answer","thread":b,"question":"b-ask","basis":thread(&w,b)["basis"],"body":"Whole first use"}));
    assert_eq!(turn(&w, a)["who"], "worker-a", "{}", turn(&w, a));
}

#[test]
fn an_uncertain_wait_over_an_open_hold_names_the_hold_first() {
    let w = Workspace::new();
    let p = pair(&w);
    let (composer, draft) = (p.composer.as_str(), p.draft.as_str());
    w.apply(
        "draft-wait",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!([composer]), false),
    );
    w.apply(
        "draft-unsure",
        "worker-a",
        wait(&w, draft, &p.draft_sortie, json!(null), true),
    );
    let step = format!("Waits for {composer} · Running; then main decides the uncertain wait");
    assert_eq!(standing(&w, draft), step);
    assert_eq!(
        blocked(&w, draft)["who"],
        "worker-a",
        "the composer's worker"
    );
    accept(&w, composer, &p.composer_sortie, "composer-done");
    assert_eq!(standing(&w, draft), "Uncertain wait · main decides");
}
