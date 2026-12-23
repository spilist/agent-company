use super::hook_fault::{age, copy_dir, told};
use super::{OWN, age_reply, begun, bind_main, handed, hook_in, pane, said};
use serde_json::{Value, json};
use std::path::PathBuf;

#[test]
fn a_route_repaired_while_another_stays_held_is_told_again_when_it_breaks() {
    let (mut w, _stand, good) = begun(
        "claude",
        vec![pane("%1", "claude", OWN, "working", json!({}))],
    );
    bind_main(&w);
    for id in ["second", "third"] {
        w.apply(id, "commander", json!({"operation":"open","title":id,"body":"Body","requirements":"x","session":"worker-a","consumer":"commander"}));
    }
    w.stop();
    w.start();
    let _ = handed(&w);
    let mut held: Vec<String> = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .filter(|id| *id != good)
        .collect();
    held.sort();
    let [a, b] = <[String; 2]>::try_from(held).unwrap();
    age_reply(&w, "request");
    let run = w.directory.path().join("run/agent-company");
    let scenario = |name: &str| -> PathBuf {
        let dir = w.directory.path().join(name);
        std::fs::create_dir_all(dir.join("agent-company/pending")).unwrap();
        std::fs::copy(
            run.join("pending").join(OWN),
            dir.join("agent-company/pending").join(OWN),
        )
        .unwrap();
        copy_dir(
            &run.join("replies").join(&good),
            &dir.join("agent-company/replies").join(&good),
        );
        dir
    };
    let call = |dir: &PathBuf, event: &str, more: Value| {
        let output = said(hook_in(&w, event, more, dir));
        let _ = std::fs::remove_file(dir.join("agent-company/reply-stop").join(OWN));
        output
    };
    let stop = |dir: &PathBuf| call(dir, "Stop", json!({}));
    let pre = |dir: &PathBuf| call(dir, "PreToolUse", json!({"tool_name":"Read"}));
    let repair = |dir: &PathBuf| {
        copy_dir(
            &run.join("replies").join(&a),
            &dir.join("agent-company/replies").join(&a),
        );
    };
    let r#break = |dir: &PathBuf| {
        std::fs::remove_dir_all(dir.join("agent-company/replies").join(&a)).unwrap();
    };

    let review = scenario("review");
    let first = stop(&review);
    assert!(
        told(&first).is_some_and(|m| m.contains(&a) && m.contains(&b)),
        "{first}"
    );
    repair(&review);
    age(&review);
    let partial_recovery = pre(&review);
    assert!(
        told(&partial_recovery).is_some_and(|m| m.contains(&b) && !m.contains(&a)),
        "the tool channel names only the route still held: {partial_recovery}"
    );
    r#break(&review);
    let recurrence = stop(&review);
    assert!(
        told(&recurrence).is_some_and(|m| m.contains(&a)),
        "a route seen repaired on the tool channel and broken again is a recurrence at Stop: {recurrence}"
    );
    assert!(
        told(&stop(&review)).is_none(),
        "the recurrence is told once"
    );
    let tool_recurrence = pre(&review);
    assert!(
        told(&tool_recurrence).is_some_and(|m| m.contains(&a)),
        "the tool channel never told the recurrence: {tool_recurrence}"
    );
    assert!(
        told(&pre(&review)).is_none(),
        "same held routes on the tool channel"
    );

    let persistent = scenario("persistent");
    assert!(told(&stop(&persistent)).is_some());
    repair(&persistent);
    age(&persistent);
    assert!(told(&pre(&persistent)).is_some());
    let still_held = stop(&persistent);
    assert!(
        told(&still_held).is_none(),
        "the still-held route is not told again at Stop after the other one is repaired: {still_held}"
    );

    let quiet_persistent = scenario("continuation-persistent");
    assert!(told(&stop(&quiet_persistent)).is_some());
    repair(&quiet_persistent);
    age(&quiet_persistent);
    let pruned = call(&quiet_persistent, "Stop", json!({"stop_hook_active":true}));
    assert!(told(&pruned).is_none(), "{pruned}");
    let kept = stop(&quiet_persistent);
    assert!(
        told(&kept).is_none(),
        "a Stop continuation keeps the still-held route's memory: {kept}"
    );

    let busy = scenario("busy");
    let memory = busy.join("agent-company/reply-fault");
    std::fs::create_dir_all(&memory).unwrap();
    let lock = std::fs::File::create(memory.join(OWN)).unwrap();
    lock.lock().unwrap();
    let contended = stop(&busy);
    let gated: Value = serde_json::from_str(&contended).unwrap();
    assert_eq!(
        gated["decision"], "block",
        "contention still gates: {contended}"
    );
    assert!(told(&contended).is_none(), "{contended}");
    assert_eq!(std::fs::read_to_string(memory.join(OWN)).unwrap(), "");
    drop(lock);
    let uncontended = stop(&busy);
    assert!(
        told(&uncontended).is_some_and(|m| m.contains(&a) && m.contains(&b)),
        "the next hook tells what a contended hook skipped: {uncontended}"
    );

    let continuation = scenario("continuation");
    assert!(told(&stop(&continuation)).is_some());
    repair(&continuation);
    age(&continuation);
    let quiet = call(&continuation, "Stop", json!({"stop_hook_active":true}));
    assert!(told(&quiet).is_none(), "{quiet}");
    r#break(&continuation);
    let after_continuation = stop(&continuation);
    assert!(
        told(&after_continuation).is_some_and(|m| m.contains(&a)),
        "a repair seen only by a Stop continuation still clears the route: {after_continuation}"
    );
}
