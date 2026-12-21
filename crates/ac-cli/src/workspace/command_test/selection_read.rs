use super::*;
use std::process::Command;

fn ac(w: &Workspace, command: &str, actor: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", command])
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn select(w: &Workspace, actor: &str) -> Value {
    serde_json::from_str(&ac(w, "select", actor)).unwrap()
}

fn row(view: &Value, task: &str) -> Value {
    view["selection"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["task"] == task)
        .cloned()
        .unwrap_or_else(|| panic!("no selection row for {task}: {view}"))
}

fn offered(board: &Value, task: &str) -> bool {
    board["idle_offer"]["goals"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["candidates"].as_array().into_iter().flatten())
        .any(|c| c["task"] == task)
}

#[test]
fn a_member_and_the_board_name_the_same_takeable_work_and_take_agrees() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("standing-worker", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing worker may take ready work."}));
    assert_eq!(thread(&w, &task)["route_role"], "main");
    let own = select(&w, "worker-b");
    assert_eq!(own["actor"], "worker-b");
    assert_eq!(row(&own, &task)["candidate"], true, "{own}");
    assert_eq!(row(&own, &task)["route"], "main");
    assert!(own["rest"].is_null());
    let board = w.show_in_view("commander", "look");
    assert_eq!(row(&board, &task)["candidate"], true);
    assert!(ac(&w, "look", "commander").contains(&format!("next {task} ")));

    // Explicitly assigned to main: take refuses it, so neither read offers it.
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_threads SET route_role=NULL WHERE id=?1",
        [&task],
    )
    .unwrap();
    let own = select(&w, "worker-b");
    assert_eq!(row(&own, &task)["candidate"], false);
    assert_eq!(row(&own, &task)["blocked"][0]["code"], "routed_elsewhere");
    assert_eq!(own["rest"]["reason"], "no takeable work");
    let board = w.show_in_view("commander", "look");
    assert_eq!(row(&board, &task)["candidate"], false);
    assert!(!offered(&board, &task));
    let look = ac(&w, "look", "commander");
    assert!(look.contains(&format!("not now {task} ")), "{look}");
    assert!(!look.contains(&format!("next {task} ")), "{look}");
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.reject(
        "explicit-main",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );

    // Back on the main route the member takes it and its own read carries the route and sortie.
    db.execute(
        "UPDATE workspace_threads SET route_role='main' WHERE id=?1",
        [&task],
    )
    .unwrap();
    let taken = w.apply(
        "standing-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let own = select(&w, "worker-b");
    assert_eq!(row(&own, &task)["candidate"], false);
    assert_eq!(row(&own, &task)["blocked"][0]["code"], "phase");
    assert_eq!(own["threads"][0]["id"], task);
    assert_eq!(
        own["journal"]["tasks"][0]["current_sortie"],
        taken["result"]["key"]
    );
    assert!(
        select(&w, "worker-a")["threads"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
