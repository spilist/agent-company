use super::Workspace;
use serde_json::{Value, json};

fn open_command(title: &str) -> Value {
    json!({"operation":"open","title":title,"body":title,"requirements":"Do the work.","session":null,"consumer":"commander"})
}

#[test]
fn new_goals_stop_at_the_limit_with_a_reason_while_work_under_a_goal_still_opens() {
    let w = Workspace::new();
    // Default limit is 5: five goals open, the sixth is refused with both numbers.
    for index in 0..5 {
        w.apply(
            &format!("open-{index}"),
            "commander",
            open_command(&format!("Goal {index}")),
        );
    }
    let view = w.show();
    assert_eq!(view["wip"]["max_open_goals"], json!(5));
    assert_eq!(view["wip"]["open_goals"], json!(5));
    assert_eq!(view["wip"]["full"], json!(true));
    let refused = w
        .command("open-full", "commander", open_command("One more goal"))
        .output()
        .unwrap();
    let message = String::from_utf8_lossy(&refused.stdout).into_owned()
        + &String::from_utf8_lossy(&refused.stderr);
    assert!(message.contains("WIP limit (5 open, limit 5)"), "{message}");
    assert!(!refused.status.success());

    // Only the commander may move the limit; an out-of-range value is refused too.
    w.reject(
        "wip-not-commander",
        "worker-a",
        json!({"operation":"wip","limit":6,"reason":"Too crowded"}),
    );
    w.reject(
        "wip-range",
        "commander",
        json!({"operation":"wip","limit":0,"reason":"Too small"}),
    );
    w.apply(
        "wip-raise",
        "commander",
        json!({"operation":"wip","limit":6,"reason":"A sixth goal is needed now"}),
    );
    let view = w.show();
    assert_eq!(view["wip"]["max_open_goals"], json!(6));
    assert_eq!(view["wip"]["full"], json!(false));
    w.apply("open-sixth", "commander", open_command("Sixth goal"));

    // At the limit again, work under an existing goal is not a new goal and still opens.
    w.apply(
        "wip-lower",
        "commander",
        json!({"operation":"wip","limit":1,"reason":"Focus on the open goals"}),
    );
    let view = w.show();
    assert_eq!(view["wip"]["full"], json!(true));
    let main = w.apply("wip-thread", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Add work under an open goal.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let view = w.show();
    let mission = view["journal"]["missions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let basis = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == main)
        .unwrap()["basis"]
        .clone();
    w.apply("wip-work", "commander", json!({"operation":"work","thread":main,"basis":basis,"mission":mission,"mission_revision":1,"title":"Under the goal","requirements":"Keep going.","consumer":"commander","session":null}));
}
