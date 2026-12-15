use super::Workspace;
use serde_json::{Value, json};
use std::process::Command;

fn expected(w: &Workspace, task: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["basis"]["task"]["expected"]
        .clone()
}

fn add_work(w: &Workspace, main: &str, mission: &str, title: &str) -> String {
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == main)
        .unwrap()["basis"]
        .clone();
    let key = title.to_ascii_lowercase().replace(' ', "-");
    w.apply(
        &format!("work-{key}"),
        "commander",
        json!({"operation":"work","thread":main,"basis":basis,"mission":mission,"mission_revision":1,"title":title,"requirements":"Do the work.","consumer":"commander","session":null}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn idle_worker_gets_the_free_candidate_and_the_held_diagnosis_is_not_reselected() {
    let w = Workspace::new();
    w.open();
    let view = w.show();
    let mission = view["journal"]["missions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let main = w.apply(
        "idle-thread",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Add work under the goal.","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let held = add_work(&w, &main, &mission, "Held diagnosis");
    // The held diagnosis is taken, then waits with its grounds and resume condition.
    let picked = w.apply(
        "take-held",
        "worker-a",
        json!({"operation":"take","task":held,"expected":expected(&w, &held)}),
    );
    w.apply(
        "wait-held",
        "worker-a",
        json!({"operation":"wait","task":held,"expected":expected(&w, &held),"sortie":picked["result"]["key"],"reason":"The gate is blocked on CI","resume_when":"CI signal collected","uncertain":false}),
    );
    let free = add_work(&w, &main, &mission, "Free candidate");
    // A second worker finishes its report, leaving the goal idle with the free work ready.
    let picked = w.apply(
        "take-first",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":expected(&w, "ws-request-task")}),
    );
    w.apply(
        "report-first",
        "worker-a",
        json!({"operation":"report","task":"ws-request-task","expected":expected(&w, "ws-request-task"),"sortie":picked["result"]["key"],"summary":"Delivered.","evidence":[{"reference":"test","observation":"Observed."}]}),
    );
    // A revision makes a question stale, but the predecessor still needs a new decision.
    let blocked = add_work(&w, &main, &mission, "Revised candidate");
    let view = w.show();
    let basis = &view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == blocked)
        .unwrap()["basis"];
    w.apply("before-revision","commander",json!({"operation":"question","thread":blocked,"basis":basis,"body":"Which scope?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    w.apply("new-scope","commander",json!({"operation":"revise","task":blocked,"expected":expected(&w,&blocked),"title":"New scope","requirements":"Check the revised scope.","consumer":"commander","reason":"New evidence"}));
    let view = w.show();
    assert_eq!(view["questions"][0]["state"], "stale");
    let offer = view["idle_offer"].clone();
    let goals = offer["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 1);
    let candidates = goals[0]["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["task"], free);
    assert!(goals[0]["idle_seconds"].is_u64());
    let held_list = offer["held"].as_array().unwrap();
    assert_eq!(held_list.len(), 1);
    assert_eq!(held_list[0]["task"], held);
    assert_eq!(held_list[0]["grounds"], "The gate is blocked on CI");
    assert_eq!(held_list[0]["by"], "worker-a");
    assert_eq!(held_list[0]["resume_when"], "CI signal collected");
    // A thread hold on the free candidate removes it and records the releaser.
    w.apply(
        "hold-free",
        "commander",
        json!({"operation":"hold","thread":free,"seconds":60,"reason":"Wait for the gate"}),
    );
    let after = w.show()["idle_offer"].clone();
    assert!(after["goals"].is_null() || after["goals"].as_array() == Some(&vec![]));
    let held_list = after["held"].as_array().unwrap();
    assert_eq!(held_list.len(), 2);
    let held_free = held_list.iter().find(|item| item["task"] == free).unwrap();
    assert_eq!(held_free["grounds"], "Wait for the gate");
    assert_eq!(held_free["by"], "commander");
    // The held diagnosis stays held: offering did not clear it and it is not a candidate.
    let held_phase = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == held)
        .unwrap()["state"]["phase"]
        .clone();
    assert_eq!(held_phase, "waiting");
    // The same facts appear in one situation-board place from the terminal.
    let look = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look"])
        .arg(&w.endpoint)
        .arg(w.credential("commander"))
        .output()
        .unwrap();
    assert!(look.status.success());
    let text = String::from_utf8_lossy(&look.stdout);
    assert!(text.contains(&free), "{text}");
    assert!(text.contains(&held), "{text}");
    assert!(text.contains("empty slots"), "{text}");
}
