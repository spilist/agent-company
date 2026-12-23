use super::super::*;
use super::goal_outcome::{accept, conclude, goal, open_goal, take_report};
use super::{main_pending, sample, until};

fn notices(w: &Workspace, mission: &str) -> Vec<String> {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["id"].as_str().unwrap().starts_with("premortem-outcome-"))
        .map(|c| c["body"].as_str().unwrap().to_owned())
        .filter(|body| body.contains(mission))
        .collect()
}

pub(super) fn registered(w: &Workspace) {
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
}

#[test]
fn main_hears_once_that_finished_work_lacks_an_outcome_and_can_apply_the_offered_request() {
    let mut w = Workspace::new();
    let main = start(&w);
    let (mission, task) = open_goal(&w, "finished", "Finished goal");
    take_report(&w, "finished", &task, "worker-a");
    accept(&w, "finished", &task);
    registered(&w);
    let before = main_pending(&w);

    let first = sample(&mut w, 1);
    let items = first["unconcluded"].as_object().unwrap();
    assert_eq!(items.len(), 1, "{first}");
    assert_eq!(items.values().next().unwrap()["goal"], json!(mission));
    assert_eq!(notices(&w, &mission).len(), 1);
    assert_eq!(main_pending(&w), before + 1);
    sample(&mut w, 2);
    assert_eq!(notices(&w, &mission).len(), 1);

    let mut next = work(&w, &main, &mission);
    next["title"] = json!("Missing half");
    let extra = w.apply("missing-half", "worker-a", next)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(main_pending(&w), before);
    cancel(&w, "drop-missing-half", &extra);
    sample(&mut w, 3);
    let told = notices(&w, &mission);
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(main_pending(&w), before + 1);

    let offered = &told[1][told[1].find('{').unwrap()..];
    let mut request: Value = serde_json::from_str(offered).unwrap();
    request["outcome"] = json!("achieved");
    request["reason"] = json!("The result matches the goal.");
    request["evidence"] = json!([{"reference":"fixture","observation":"Read the result."}]);
    w.apply("offered", "commander", request);
    assert_eq!(goal(&w.show(), &mission)["outcome"], "achieved");
    assert_eq!(main_pending(&w), before);
    let last = sample(&mut w, 4);
    assert_eq!(last["unconcluded"], json!({}), "{last}");
    assert_eq!(notices(&w, &mission).len(), 2);
}

#[test]
fn a_full_goal_limit_names_the_finished_goals_that_would_free_room() {
    let w = Workspace::new();
    let main = start(&w);
    let (finished, task) = open_goal(&w, "finished", "Finished goal");
    take_report(&w, "finished", &task, "worker-a");
    accept(&w, "finished", &task);
    let (unfinished, _) = open_goal(&w, "unfinished", "Unfinished goal");
    w.apply(
        "limit",
        "commander",
        json!({"operation":"wip","limit":2,"reason":"Fill the limit"}),
    );
    let refused = w
        .command("one-more", "worker-a", interpret(&w, &main))
        .output()
        .unwrap();
    assert!(!refused.status.success());
    let message = String::from_utf8(refused.stderr).unwrap();
    assert!(
        message.contains(&format!(
            "Work is finished on {finished}; close it with `conclude_goal`"
        )),
        "{message}"
    );
    assert!(!message.contains(&unfinished), "{message}");
    conclude(&w, "close-finished", &finished, "achieved");
    w.apply("one-more-again", "worker-a", interpret(&w, &main));
}
