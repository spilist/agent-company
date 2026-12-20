use super::Workspace;
use super::delivery::worker::{STARTER, register_starter};
use super::delivery::{Overlord, until};
use super::seat_loop;
use serde_json::{Value, json};
use sha2::Digest;
use std::process::Command;

const A: &str = "ws-follow-task";

fn expected(w: &Workspace, task: &str) -> Value {
    let view = w.show();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == json!({"kind":"task","id":task}))
        .unwrap();
    thread["basis"]["task"]["expected"].clone()
}
fn take(w: &Workspace, key: &str, actor: &str, task: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"take","task":task,"expected":expected(w, task)}),
    )
}
fn report(w: &Workspace, key: &str, actor: &str, task: &str, sortie: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"report","task":task,"expected":expected(w, task),
            "sortie":sortie,"summary":"The condition was handled.",
            "evidence":[{"reference":"fixture","observation":"The work was delivered."}]}),
    )
}
fn accept(w: &Workspace, key: &str, actor: &str, task: &str, counterexample: &str) -> Value {
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    let report = row["latest_report"].as_str().unwrap();
    w.apply(
        key,
        actor,
        json!({"operation":"assess","task":task,"expected":expected(w, task),
            "report":report,"verdict":"accept","summary":"The result is checked.",
            "evidence":[{"reference":"fixture","observation":format!("Counterexample: {counterexample}\nRuled out by the fixture path.")}]}),
    )
}
fn grant(w: &Workspace, key: &str, actor: &str, scope: Value, capability: &str) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        key,
        "commander",
        json!({"operation":"grant","session":actor,"scope":scope,"capabilities":[capability],
            "source":source,"reason":"Fixture bounded authority"}),
    );
}
fn register(w: &Workspace, actor: &str) {
    w.apply(
        &format!("register-{actor}"),
        "commander",
        json!({"operation":"register","session":actor,"engine":"claude","provider_session":format!("fixture-{actor}"),"label":actor}),
    );
    let keyed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "key", w.store.to_str().unwrap(), actor])
        .output()
        .unwrap();
    assert!(keyed.status.success());
}
#[test]
fn an_existing_follow_up_condition_is_next_and_only_a_fresh_grant_takes_it() {
    let w = Workspace::new();
    let requirements_a =
        "1. Counterexample: the first condition is hidden.\nRuled out by the first result.";
    w.apply(
        "follow",
        "commander",
        json!({"operation":"open","title":"Follow up","body":"Handle the first condition",
            "requirements":requirements_a,"consumer":"commander","session":"worker-a"}),
    );
    grant(
        &w,
        "grant-a-work",
        "worker-a",
        json!({"kind":"target","key":format!("task:{A}")}),
        "work",
    );
    let taken_a = take(&w, "take-a", "worker-a", A);
    let sortie_a = taken_a["result"]["key"].as_str().unwrap().to_owned();
    report(&w, "report-a", "worker-a", A, &sortie_a);
    accept(
        &w,
        "accept-a",
        "commander",
        A,
        "the first condition is hidden.",
    );
    let before_a = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == A)
        .unwrap()
        .clone();
    let before_grant = w.show()["grants"].clone();
    let requirements_b =
        "1. Counterexample: the follow-up task is hidden.\nRuled out by the next condition.";
    let thread_a = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == json!({"kind":"task","id":A}))
        .unwrap()
        .clone();
    let mission = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == A)
        .unwrap()["mission"]
        .as_str()
        .unwrap()
        .to_owned();
    let followed = w.apply(
        "follow-b",
        "commander",
        json!({"operation":"work","thread":A,"basis":thread_a["basis"],"mission":mission,
            "mission_revision":1,"title":"Second condition","requirements":requirements_b,
            "consumer":"worker-b","session":null}),
    );
    let b = followed["result"]["object"].as_str().unwrap().to_owned();
    let shown = w.show();
    assert_eq!(shown["next"]["action"], "take", "{}", shown["next"]);
    assert_eq!(shown["next"]["task"], b, "{}", shown["next"]);
    assert_eq!(
        shown["next"]["condition"],
        "Counterexample: the follow-up task is hidden. Ruled out by the next condition.",
        "{}",
        shown["next"]
    );

    let old = w
        .command(
            "old-take-b",
            "worker-a",
            json!({"operation":"take","task":b,"expected":expected(&w, &b)}),
        )
        .output()
        .unwrap();
    assert_eq!(old.status.code(), Some(2), "old authority must not take B");
    register(&w, "worker-c");
    register(&w, "worker-d");
    grant(
        &w,
        "grant-c-work",
        "worker-c",
        json!({"kind":"target","key":format!("task:{b}")}),
        "work",
    );
    grant(
        &w,
        "grant-d-work",
        "worker-d",
        json!({"kind":"target","key":format!("task:{b}")}),
        "work",
    );
    let mut command_c = w.command(
        "take-c",
        "worker-c",
        json!({"operation":"take","task":b,"expected":expected(&w, &b)}),
    );
    let mut command_d = w.command(
        "take-d",
        "worker-d",
        json!({"operation":"take","task":b,"expected":expected(&w, &b)}),
    );
    let (c, d) = std::thread::scope(|scope| {
        let c = scope.spawn(move || command_c.output().unwrap());
        let d = scope.spawn(move || command_d.output().unwrap());
        (c.join().unwrap(), d.join().unwrap())
    });
    assert_ne!(
        c.status.success(),
        d.status.success(),
        "exactly one take wins"
    );
    let (winner, winner_key, receipt) = if c.status.success() {
        ("worker-c", "take-c", c)
    } else {
        ("worker-d", "take-d", d)
    };
    let taken: Value = serde_json::from_slice(&receipt.stdout).unwrap();
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    let row_b = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == b)
        .unwrap()
        .clone();
    assert_eq!(
        row_b["sorties"].as_array().unwrap().len(),
        1,
        "one sortie only"
    );
    assert_eq!(row_b["sorties"][0]["owner"], winner);
    assert_eq!(row_b["sorties"][0]["id"], sortie);
    assert_eq!(row_b["state"]["phase"], "running");
    let _ = winner_key;
    report(&w, "report-b", winner, &b, &sortie);
    grant(
        &w,
        "grant-b-assess",
        "worker-b",
        json!({"kind":"target","key":format!("task:{b}")}),
        "assess",
    );
    let shown = w.show();
    assert_eq!(shown["next"]["action"], "assess", "{}", shown["next"]);
    assert_eq!(shown["next"]["actor"], "worker-b", "{}", shown["next"]);
    accept(
        &w,
        "accept-b",
        "worker-b",
        &b,
        "the follow-up task is hidden.",
    );
    let after = w.show();
    let after_a = after["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == A)
        .unwrap()
        .clone();
    assert_eq!(
        before_a, after_a,
        "past A report and assessment stay byte-identical"
    );
    for grant in before_grant.as_array().unwrap() {
        assert!(
            after["grants"].as_array().unwrap().contains(grant),
            "old grant preserved"
        );
    }
    assert!(
        after["next"]["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("achieved:")),
        "{}",
        after["next"]
    );
}

#[test]
fn a_reported_condition_names_its_independent_consumer_to_assess() {
    let w = Workspace::new();
    let requirements = "1. Counterexample: the report is judged by its author.\nRuled out by an independent consumer.";
    w.apply(
        "report-task",
        "commander",
        json!({"operation":"open","title":"Independent judge","body":"Deliver and assess",
            "requirements":requirements,"consumer":"worker-b","session":"worker-a"}),
    );
    let task = "ws-report-task-task";
    grant(
        &w,
        "grant-work",
        "worker-a",
        json!({"kind":"target","key":format!("task:{task}")}),
        "work",
    );
    grant(
        &w,
        "grant-assess",
        "worker-b",
        json!({"kind":"target","key":format!("task:{task}")}),
        "assess",
    );
    let taken = take(&w, "take", "worker-a", task);
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    report(&w, "report", "worker-a", task, &sortie);
    let before_report = w.show()["journal"]["tasks"][0]["reports"].clone();
    let next = w.show()["next"].clone();
    assert_eq!(next["action"], "assess", "{next}");
    assert_eq!(next["task"], task, "{next}");
    assert_eq!(next["actor"], "worker-b", "{next}");
    assert_eq!(
        next["condition"],
        "Counterexample: the report is judged by its author. Ruled out by an independent consumer.",
        "{next}"
    );
    accept(
        &w,
        "accept",
        "worker-b",
        task,
        "the report is judged by its author.",
    );
    let after = w.show();
    assert_eq!(after["journal"]["tasks"][0]["reports"], before_report);
    assert!(
        after["next"]["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("achieved:")),
        "{}",
        after["next"]
    );
}

#[test]
fn seat_no_work_names_the_next_assess_instead_of_no_work() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    let task = "ws-request-task";
    let taken = w.apply(
        "take-main",
        STARTER,
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    w.apply(
        "report-main",
        STARTER,
        json!({"operation":"report","task":task,"expected":w.basis(),"sortie":sortie,
            "summary":"Ready for the consumer.","evidence":[{"reference":"fixture","observation":"Delivered."}]}),
    );
    seat_loop::enable(&w);
    let reason = until("next assess reason", || {
        let reason = w.show()["seat"]["reason"].as_str()?.to_owned();
        reason.starts_with("next_assess:").then_some(reason)
    });
    assert!(reason.contains(task), "{reason}");
    assert!(
        stand.posts(201).is_empty(),
        "no window is opened for a reported task"
    );
    w.stop();
}

#[test]
fn an_open_goal_revision_condition_is_materialized_once_and_taken() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let _stand = Overlord::start(&w, vec![]);
    w.start();
    w.apply(
        "register-a",
        "commander",
        json!({"operation":"register","session":"worker-a","engine":"codex","provider_session":"fixture-worker-a","label":"worker-a"}),
    );
    let thread = w.apply(
        "condition-discussion",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Remaining goal condition","session":"worker-a"}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let shown = w.show();
    let source = shown["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == thread)
        .unwrap()["source"]
        .clone();
    let basis = shown["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    let intent = "1. Counterexample: an open goal condition has no task.\nRuled out by materializing the next condition.";
    let mission = w.apply(
        "open-revision-goal",
        "commander",
        json!({"operation":"interpret","thread":thread,"basis":basis,"mission":null,
            "mission_revision":null,"title":"Open revision goal","intent":intent,
            "source":source,"reason":"Preserve the goal condition","repository":null}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    register_starter(&w);
    seat_loop::bind_main(&w, source.clone());
    grant(
        &w,
        "grant-main-create",
        STARTER,
        json!({"kind":"company"}),
        "create",
    );
    grant(
        &w,
        "grant-main-assess",
        STARTER,
        json!({"kind":"company"}),
        "assess",
    );
    seat_loop::enable(&w);
    let created = until("condition task created", || {
        let view = w.show();
        view["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["mission"] == mission)
            .cloned()
    });
    assert_eq!(
        created["revisions"].as_array().unwrap().last().unwrap()["title"],
        "Counterexample: an open goal condition has no task. Ruled out by materializing the next condition."
    );
    let condition = "Counterexample: an open goal condition has no task. Ruled out by materializing the next condition.";
    let digest: String = sha2::Sha256::digest(format!("{mission}:1:{condition}").as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let request_key = format!("next-{}", &digest[..48]);
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    let replay = w.apply(
        &request_key,
        STARTER,
        json!({"operation":"work","thread":thread,"basis":basis,"mission":mission,
            "mission_revision":1,"title":"Counterexample: an open goal condition has no task. Ruled out by materializing the next condition.",
            "requirements":format!("1. {condition}"),"consumer":STARTER,"session":null,"repository":null}),
    );
    assert_eq!(replay["result"]["object"], created["id"]);
    let tasks: Vec<Value> = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["mission"] == mission)
        .cloned()
        .collect();
    assert_eq!(tasks.len(), 1, "the same condition creates one task only");
    let task = created["id"].as_str().unwrap().to_owned();
    register(&w, "worker-c");
    grant(
        &w,
        "grant-c-work",
        "worker-c",
        json!({"kind":"target","key":format!("task:{task}")}),
        "work",
    );
    let task_thread = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == json!({"kind":"task","id":task}))
        .unwrap()
        .clone();
    w.apply(
        "assign-c",
        STARTER,
        json!({"operation":"assign","thread":task_thread["id"],"generation":task_thread["generation"],
            "expected":task_thread["basis"]["task"]["expected"],"session":"worker-c","reason":"Fresh worker takes next condition"}),
    );
    let taken = take(&w, "take-c", "worker-c", &task);
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    report(&w, "report-c", "worker-c", &task, &sortie);
    let next = w.show()["next"].clone();
    assert_eq!(next["action"], "assess", "{next}");
    assert_eq!(next["actor"], STARTER, "{next}");
    accept(
        &w,
        "accept-c",
        STARTER,
        &task,
        "an open goal condition has no task. Ruled out by materializing the next condition.",
    );
    assert!(
        w.show()["next"]["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("achieved:")),
        "{}",
        w.show()["next"]
    );
    w.stop();
}
