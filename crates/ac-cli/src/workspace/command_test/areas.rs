use super::*;

const MISSION: &str = "ws-request-mission";

fn place(area: &str) -> Value {
    json!({"operation":"place","mission":MISSION,"area":area,"reason":"Fixture placement."})
}
fn api(w: &Workspace, path: &str) -> Value {
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    ureq::get(format!("{}/api/{path}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap()
}
fn area_goals(view: &Value, area: &str) -> Value {
    view["boards"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["key"] == format!("area:{area}"))
        .unwrap()["goals"]
        .clone()
}

#[test]
fn a_goal_is_placed_in_one_named_area_by_those_who_manage_it_and_the_state_groups_goals_by_area() {
    let w = Workspace::new();
    w.open();
    let view = w.show();
    assert_eq!(view["boards"]["no_area"]["goals"], 1);
    assert_eq!(view["boards"]["no_area"]["goal_ids"], json!([MISSION]));

    w.reject("no-authority", "worker-b", place("board"));
    w.reject("no-such-area", "commander", place("nowhere"));
    w.reject(
        "no-such-goal",
        "commander",
        json!({"operation":"place","mission":"absent","area":"board","reason":"Fixture."}),
    );
    w.reject(
        "no-reason",
        "commander",
        json!({"operation":"place","mission":MISSION,"area":"board","reason":" "}),
    );
    assert_eq!(w.show()["boards"]["no_area"]["goals"], 1);

    let receipt = w.apply("place-1", "commander", place("board"));
    assert_eq!(receipt["result"]["previous"], Value::Null);
    let view = w.show();
    assert_eq!(area_goals(&view, "board"), json!([MISSION]));
    assert_eq!(view["boards"]["no_area"]["goals"], 0);
    assert_eq!(view["boards"]["no_area"]["goal_ids"], json!([]));

    w.apply(
        "manage-grant",
        "commander",
        json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["manage"],"source":view["comments"][0]["source"],"reason":"Fixture management authority."}),
    );
    let moved = w.apply("place-2", "worker-a", place("conversation"));
    assert_eq!(moved["result"]["previous"], "board");
    let view = w.show();
    assert_eq!(area_goals(&view, "board"), json!([]));
    assert_eq!(area_goals(&view, "conversation"), json!([MISSION]));
}

#[test]
fn conversations_are_listed_by_the_commanders_last_word_and_found_by_what_was_said() {
    let w = Workspace::new();
    w.open();
    let said = |key: &str, actor: &str, thread: &str, body: &str| {
        w.apply(
            key,
            actor,
            json!({"operation":"comment","thread":thread,"body":body}),
        );
    };
    w.apply("second", "commander", json!({"operation":"open","title":"Second","body":"Second matter\nwith more","requirements":"1. Done.","session":"worker-a","consumer":"commander"}));
    let first = "ws-request-task";
    let second = "ws-second-task";
    said("reply", "worker-a", second, "Looking at it\nnow");
    let order = |view: &Value| -> Vec<String> {
        view["recent"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["thread"].as_str().unwrap().to_owned())
            .collect()
    };
    let view = w.show();
    assert_eq!(order(&view), [second, first]);
    assert_eq!(view["recent"][0]["last"]["who"], "worker-a");
    assert_eq!(view["recent"][0]["last"]["line"], "Looking at it");
    assert!(view["recent"][0]["commander_at"].is_string());

    said("again", "commander", first, "Back to the first");
    said("later-reply", "worker-a", second, "More on the second");
    let view = w.show();
    assert_eq!(order(&view), [first, second], "the commander's word decides");
    assert_eq!(view["recent"][0]["last"]["who"], "commander");

    let found = api(&w, "search?q=SECOND%20matter");
    assert_eq!(found["threads"].as_array().unwrap().len(), 1);
    assert_eq!(found["threads"][0]["thread"], second);
    assert_eq!(found["threads"][0]["line"], "Second matter");
    let found = api(&w, "search?q=second");
    assert_eq!(found["threads"][0]["thread"], second);
    assert_eq!(found["threads"][0]["count"], 2);
    assert_eq!(api(&w, "search?q=absent-text")["threads"], json!([]));
}
