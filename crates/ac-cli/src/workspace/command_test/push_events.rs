use super::*;

/// Exercise the real authenticated process boundary: a notification must survive a later
/// task cancellation even when both changes happen before the dispatcher can observe them.
#[test]
fn notification_events_follow_committed_commands_and_survive_immediate_close() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    // A selected endpoint keeps events in the durable queue while no Overlord is reachable.
    // The task under test is event capture, so enrollment is supplied as fixture state.
    let devices = Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    w.apply(
        "agent-comment",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"A new agent comment"}),
    );
    let q = question(&w, &task, "commander");
    w.apply("agent-question", "worker-a", q.clone());
    // Replaying the same authenticated request cannot produce another notification.
    w.apply("agent-question", "worker-a", q);
    cancel(&w, "close-work", &task);
    w.apply(
        "human-comment",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Human follow-up"}),
    );
    w.apply(
        "after-close",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"Late agent follow-up"}),
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let rows: Vec<(String, String, String)> = db
        .prepare(
            "SELECT kind,thread,body FROM workspace_push_outbox WHERE thread=?1 ORDER BY sequence",
        )
        .unwrap()
        .query_map([&task], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        rows,
        vec![
            ("comment".into(), task.clone(), "A new agent comment".into()),
            (
                "decision".into(),
                task.clone(),
                "Which boundary should this observation cover?".into()
            )
        ]
    );
}

#[test]
fn goal_comment_capture_stops_when_the_goal_closes() {
    let w = Workspace::new();
    let main = start(&w);
    let (mission, task) = create_work(&w, &main);
    let goal_thread = w.apply("goal-discuss", "commander", json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"Goal discussion","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let devices = Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    w.apply(
        "goal-open-comment",
        "worker-a",
        json!({"operation":"comment","thread":goal_thread,"body":"Goal is open"}),
    );
    cancel(&w, "close-goal-work", &task);
    w.apply(
        "goal-closed-comment",
        "worker-a",
        json!({"operation":"comment","thread":goal_thread,"body":"Goal is closed"}),
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let rows: Vec<String> = db
        .prepare("SELECT body FROM workspace_push_outbox WHERE thread=?1 ORDER BY sequence")
        .unwrap()
        .query_map([&goal_thread], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(rows, vec!["Goal is open"]);
}
