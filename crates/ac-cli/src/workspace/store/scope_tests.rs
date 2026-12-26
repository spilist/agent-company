use super::super::screen::narrow_to_open_work;
use super::scope_value;
use serde_json::{Value, json};

fn board(threads: usize, history: usize, elsewhere: usize) -> Value {
    let mut rows = vec![];
    let (mut comments, mut attempts, mut proposals, mut tasks, mut work) =
        (vec![], vec![], vec![], vec![], vec![]);
    let mut add = |id: String, mission: &str, done: bool, rows: &mut Vec<Value>| {
        rows.push(json!({"id": id, "done": done, "target": {"kind": "task", "id": id}, "status": {"needs_me": false}}));
        for n in 0..history {
            let actor = if n % 5 == 0 { "commander" } else { "worker" };
            comments.push(json!({"id": format!("{id}-c{n:04}"), "thread": id, "actor": actor, "body": "x".repeat(400)}));
            attempts.push(json!({"id": format!("{id}-a{n:04}"), "thread": id, "session": "worker", "messages": [{"id": format!("{id}-c{n:04}"), "digest": "d"}]}));
            proposals.push(json!({"id": format!("{id}-p{n:04}"), "thread": id}));
        }
        tasks.push(json!({"id": id, "mission": mission, "state": {"phase": if done { "accepted" } else { "running" }}, "assessments": [{"summary": "y".repeat(300)}]}));
        if mission == "m" {
            work.push(json!({"task": id, "phase": if done { "accepted" } else { "running" }, "conditions": [{"square": "met", "text": "z".repeat(600)}]}));
        }
    };
    let mut on_board = vec![];
    for n in 0..threads {
        let id = format!("t{n}");
        on_board.push(json!(id));
        add(id, "m", n > 0, &mut rows);
    }
    let mut other = vec![];
    for n in 0..elsewhere {
        let id = format!("o{n}");
        other.push(json!(id));
        add(id, "n", true, &mut rows);
    }
    json!({
        "boards": {"list": [
            {"key": "mission:m", "threads": on_board, "goals": ["m"]},
            {"key": "mission:n", "threads": other, "goals": ["n"]},
        ]},
        "threads": rows,
        "comments": comments,
        "delivery": {"attempts": attempts, "pending": [], "prior_main": {}},
        "questions": [
            {"id": "q-older", "thread": "o1", "state": "superseded"},
            {"id": "q-other", "thread": "o1", "state": "superseded"},
            {"id": "q-old", "thread": "o1", "state": "superseded", "supersedes": "q-older"},
            {"id": "q-open", "thread": "o0", "state": "yours", "basis": "b", "supersedes": "q-old"},
            {"id": "q-done", "thread": "t1", "state": "answered", "basis": "b", "response_basis": "r", "rule_changes": "| t |", "rule_changes_html": "<table>"},
        ],
        "wiki": {"proposals": proposals, "owed": [], "decisions_made": [], "report_reviews": []},
        "frames": [], "interpretations": [],
        "owed_replies": [{"id": "own", "thread": "t0"}, {"id": "away", "thread": "o1"}, {"id": "goal", "thread": "o2", "goal_proposal": {"title": "T"}}],
        "journal": {"tasks": tasks},
        "goals": [{"mission": "m", "work": work}, {"mission": "n", "work": [{"task": "o0", "phase": "accepted", "conditions": []}]}],
        "sessions": [{"id": "worker", "label": "W"}, {"id": "retired", "label": "R"}],
        "drafts": [{"id": "draft-1", "body": "kept"}],
        "terminal": {"statements": []}, "grants": [{"session": "worker"}],
    })
}

fn scoped(mut value: Value, selected: Option<&str>) -> Value {
    narrow_to_open_work(&mut value, selected, true);
    let board: Vec<String> =
        serde_json::from_value(value["boards"]["list"][0]["threads"].clone()).unwrap();
    let threads = value["threads"].as_array().unwrap().clone();
    let proposals = value["wiki"]["proposals"].as_array_mut().unwrap();
    proposals.retain(|row| {
        let thread = threads.iter().find(|thread| thread["id"] == row["thread"]);
        let done = thread.unwrap()["done"] == true;
        let id = row["thread"].as_str().unwrap();
        crate::workspace::wiki::preview::sent(id, done, false, selected, Some(&board))
    });
    let labels = json!({
        "threads": [],
        "tasks": value["journal"]["tasks"].as_array().unwrap().iter()
            .map(|task| json!({"id": task["id"], "mission": task["mission"]})).collect::<Vec<_>>(),
    });
    scope_value(&mut value, "mission:m", selected, labels);
    value
}

fn ids(value: &Value, list: &str) -> Vec<String> {
    value
        .pointer(list)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| row["id"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_scoped_screen_holds_its_board_and_keeps_what_a_card_or_a_decision_draws() {
    let value = scoped(board(3, 6, 3), None);
    assert_eq!(value["scope"], "mission:m");
    let shown = ids(&value, "/comments");
    assert_eq!(shown.iter().filter(|id| id.starts_with("t0-")).count(), 6);
    assert_eq!(
        shown
            .iter()
            .filter(|id| id.starts_with("t1-"))
            .collect::<Vec<_>>(),
        ["t1-c0000", "t1-c0005"]
    );
    assert!(
        shown.iter().all(|id| !id.starts_with("o1")),
        "another board's messages leaked: {shown:?}"
    );
    assert_eq!(
        ids(&value, "/questions"),
        ["q-older", "q-old", "q-open", "q-done"]
    );
    assert!(ids(&value, "/threads").contains(&"o0".to_owned()));
    assert!(shown.contains(&"o0-c0005".to_owned()));
    assert!(ids(&value, "/threads").contains(&"o2".to_owned()));
    assert_eq!(ids(&value, "/owed_replies"), ["own", "goal"]);
    let proposals: Vec<_> = (0..6).map(|n| format!("t0-p{n:04}")).collect();
    assert_eq!(ids(&value, "/wiki/proposals"), proposals);
    assert_eq!(value["owed_replies_elsewhere"], 1);
    for key in ["basis", "rule_changes", "rule_changes_html"] {
        assert!(value["questions"][3].get(key).is_none(), "{key}");
    }
    assert_eq!(value["questions"][2]["basis"], "b");
    let work = &value["goals"][0]["work"];
    assert_eq!(
        work[0]["conditions"][0]["text"].as_str().unwrap().len(),
        600
    );
    assert_eq!(work[1]["conditions"][0]["text_preview"], true);
    assert!(value["goals"][1]["work"].as_array().unwrap().is_empty());
    assert!(value["journal"]["tasks"][1].get("assessments").is_some());
    assert!(value["journal"]["tasks"][0].get("assessments").is_some());
    assert_eq!(ids(&value, "/drafts"), ["draft-1"]);
    assert!(value.get("terminal").is_none());
    assert_eq!(value["grants"], json!([]));
    assert_eq!(ids(&value, "/sessions"), ["worker"]);
}

#[test]
fn the_selected_conversation_keeps_its_whole_history_inside_a_scope() {
    let value = scoped(board(3, 6, 0), Some("t2"));
    let shown = ids(&value, "/comments");
    assert_eq!(shown.iter().filter(|id| id.starts_with("t2-")).count(), 6);
    let attempts = ids(&value, "/delivery/attempts");
    assert_eq!(
        attempts.iter().filter(|id| id.starts_with("t2-")).count(),
        6
    );
    assert!(value["journal"]["tasks"][2].get("assessments").is_some());
    assert_eq!(
        value["goals"][0]["work"][2]["conditions"][0]["text"]
            .as_str()
            .unwrap()
            .len(),
        600
    );
}

#[test]
fn a_scoped_screen_does_not_grow_with_history_outside_its_board_or_inside_folded_conversations() {
    let size = |threads, history, elsewhere| {
        let mut value = scoped(board(threads, history, elsewhere), None);
        value["sessions"] = json!([]);
        for row in value["labels"]["tasks"].as_array().unwrap() {
            assert!(row.to_string().len() < 200, "{row}");
        }
        value["labels"] = Value::Null;
        serde_json::to_vec(&value).unwrap().len()
    };
    let base = size(4, 10, 3);
    assert_eq!(size(4, 10, 6), base);
    let open_growth = size(1, 20, 3) - size(1, 10, 3);
    assert_eq!(size(4, 20, 3) - base, open_growth);
}
