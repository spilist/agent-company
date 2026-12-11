//! `ac workspace look ENDPOINT KEY`: the human level-0 board as a short text.
//!
//! One line per item, each line naming the command that opens that part in
//! `ac workspace show` (progressive disclosure: pointers, not context). Every
//! number comes from the same `View` the human page draws from. Anything the
//! snapshot does not carry prints as unknown; a missing optional field never
//! fails the board.

use serde_json::Value;

/// The drill-down command for `jq_filter` against `ac workspace show`.
fn drill(endpoint: &str, credential: &str, jq_filter: &str) -> String {
    format!("ac workspace show {endpoint} {credential} | jq '{jq_filter}'")
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or("기록 없음").to_owned()
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn len(value: &Value) -> usize {
    array(value).len()
}

/// One `jq` drill per item, capped, with the counting line.
fn item_lines(
    lines: &mut Vec<String>,
    items: &[Value],
    endpoint: &str,
    credential: &str,
    jq_filter: &str,
    cap: usize,
    label: fn(&Value) -> String,
) {
    for (shown, item) in items.iter().enumerate() {
        if shown >= cap {
            break;
        }
        let mut line = label(item);
        line.push(' ');
        line.push_str(&drill(endpoint, credential, jq_filter));
        lines.push(line);
    }
    if items.len() > cap {
        lines.push(format!(
            "... {} more {}",
            items.len() - cap,
            drill(endpoint, credential, jq_filter)
        ));
    }
}

const TEXT_CAP: usize = 12;

/// Build the level-0 short text from one fetched `View` snapshot.
pub(super) fn board_lines(view: &Value, endpoint: &str, credential: &str) -> Vec<String> {
    let mut lines = vec![format!(
        "situation board viewer {} observed_at {} {}",
        text(&view["actor"]),
        text(&view["idle_offer"]["observed_at"]),
        drill(endpoint, credential, ".idle_offer")
    )];

    // Decisions and the questions behind them. `decisions` is viewer-scoped
    // (the Lean `decides` rule), so the raw question states ride beside it:
    // zero decisions with open questions is lawfully possible and visible.
    let questions = array(&view["questions"]);
    let current: Vec<&Value> = questions
        .iter()
        .filter(|q| q["current"].as_bool() == Some(true))
        .collect();
    let yours = current
        .iter()
        .filter(|q| q["state"].as_str() == Some("yours"))
        .count();
    let waiting = current
        .iter()
        .filter(|q| q["state"].as_str() == Some("waiting"))
        .count();
    lines.push(format!(
        "decisions {} questions current {} yours {} waiting {} {}",
        len(&view["decisions"]),
        current.len(),
        yours,
        waiting,
        drill(endpoint, credential, ".decisions")
    ));
    lines.push(format!(
        "owed replies {} {}",
        len(&view["owed_replies"]),
        drill(endpoint, credential, ".owed_replies")
    ));

    // Goals and their conditions, one line per open goal.
    let goals = array(&view["goals"]);
    let open: Vec<&Value> = goals
        .iter()
        .filter(|g| g["closed"].as_bool() != Some(true))
        .collect();
    lines.push(format!(
        "goals open {} closed {} {}",
        open.len(),
        goals.len() - open.len(),
        drill(endpoint, credential, ".goals")
    ));
    item_lines(
        &mut lines,
        &open.iter().map(|v| (*v).clone()).collect::<Vec<_>>(),
        endpoint,
        credential,
        ".goals[] | select(.closed != true)",
        TEXT_CAP,
        |goal| {
            format!(
                "goal {} {} met {} work {}",
                text(&goal["mission"]),
                text(&goal["title"]),
                goal["met"].as_u64().unwrap_or(0),
                len(&goal["work"])
            )
        },
    );

    // Standing conditions needing attention or unknown.
    let conditions = array(&view["conditions"]);
    let attention = conditions
        .iter()
        .filter(|c| c["level"].as_str() == Some("attention"))
        .count();
    let unknown = conditions
        .iter()
        .filter(|c| c["level"].as_str() == Some("unknown"))
        .count();
    let ok = conditions
        .iter()
        .filter(|c| c["level"].as_str() == Some("ok"))
        .count();
    let open_conditions: Vec<Value> = conditions
        .iter()
        .filter(|c| c["level"].as_str() != Some("ok"))
        .cloned()
        .collect();
    lines.push(format!(
        "conditions attention {} unknown {} ok {} {}",
        attention,
        unknown,
        ok,
        drill(
            endpoint,
            credential,
            ".conditions | map(select(.level != \"ok\"))"
        )
    ));
    item_lines(
        &mut lines,
        &open_conditions,
        endpoint,
        credential,
        ".conditions[] | select(.level != \"ok\")",
        TEXT_CAP,
        |c| {
            format!(
                "condition {} {} since {}",
                text(&c["subject"]),
                text(&c["level"]),
                text(&c["since"])
            )
        },
    );

    // Blocked: waiting tasks from the journal phases.
    let tasks = array(&view["journal"]["tasks"]);
    let waiting_tasks: Vec<Value> = tasks
        .iter()
        .filter(|t| t["state"]["phase"].as_str() == Some("waiting"))
        .cloned()
        .collect();
    let held = len(&view["idle_offer"]["held"]);
    lines.push(format!(
        "blocked waiting_tasks {} held {} {}",
        waiting_tasks.len(),
        held,
        drill(
            endpoint,
            credential,
            ".journal.tasks | map(select(.state.phase == \"waiting\"))"
        )
    ));
    item_lines(
        &mut lines,
        &waiting_tasks,
        endpoint,
        credential,
        ".journal.tasks[] | select(.state.phase == \"waiting\")",
        TEXT_CAP,
        |t| format!("waiting {} {}", text(&t["id"]), text(&t["state"]["phase"])),
    );

    // Who does what: threads with an assigned session whose task has not
    // accepted or cancelled. `Session` has no closed flag, so liveness is
    // read from the binding plus the task phase.
    let threads = array(&view["threads"]);
    let phases: std::collections::HashMap<&str, &str> = tasks
        .iter()
        .filter_map(|t| {
            Some((
                t["id"].as_str()?,
                t["state"]["phase"].as_str().unwrap_or("기록 없음"),
            ))
        })
        .collect();
    let active: Vec<Value> = threads
        .iter()
        .filter(|thread| {
            if thread["session"].is_null() || thread["target"]["kind"].as_str() != Some("task") {
                return false;
            }
            let task = thread["target"]["id"].as_str().unwrap_or("");
            match phases.get(task) {
                Some(phase) => *phase != "accepted" && *phase != "cancelled",
                None => true,
            }
        })
        .cloned()
        .collect();
    let registered = view["sessions"]
        .as_array()
        .map_or("기록 없음".to_owned(), |sessions| {
            sessions.len().to_string()
        });
    lines.push(format!(
        "sessions active {} (bound, non-terminal task) registered {} {}",
        active.len(),
        registered,
        drill(endpoint, credential, ".sessions")
    ));
    item_lines(
        &mut lines,
        &active,
        endpoint,
        credential,
        ".threads[] | select(.session and .target.kind == \"task\")",
        TEXT_CAP,
        |thread| {
            format!(
                "thread {} session {} {}",
                text(&thread["id"]),
                text(&thread["session"]),
                text(&thread["status"]["label"])
            )
        },
    );

    // Push devices and overlord panes ride in the same snapshot; missing
    // stays unknown rather than failing the board.
    match view["push_devices"].as_u64() {
        Some(count) => lines.push(format!(
            "push devices {count} {}",
            drill(endpoint, credential, ".push_devices")
        )),
        None => lines.push(format!(
            "push devices 기록 없음 {}",
            drill(endpoint, credential, ".push_devices")
        )),
    }
    let panes = view["panes"]
        .as_object()
        .map_or("기록 없음".to_owned(), |panes| panes.len().to_string());
    let openings = view["terminal_openings"]
        .as_array()
        .map_or("기록 없음".to_owned(), |openings| {
            openings.len().to_string()
        });
    lines.push(format!(
        "panes {panes} terminal_openings {openings} {}",
        drill(endpoint, credential, "{panes, terminal_openings}")
    ));

    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        json!({
            "actor": "main",
            "idle_offer": {"observed_at": "2026-12-11T00:00:00Z", "held": [], "goals": []},
            "decisions": [],
            "questions": [
                {"id": "q1", "thread": "t1", "current": true, "state": "waiting"},
                {"id": "q2", "thread": "t2", "current": false, "state": "stale"}
            ],
            "owed_replies": [{"comment": "c1", "thread": "t1", "session": "s1", "body": "x", "digest": "d", "recorded_at": "r"}],
            "goals": [
                {"mission": "m1", "title": "Open goal", "closed": false, "met": 2, "work": [{"task": "task1"}]},
                {"mission": "m2", "title": "Done goal", "closed": true, "met": 1, "work": []}
            ],
            "conditions": [
                {"subject": "db pool", "level": "attention", "since": "2026-12-10T00:00:00Z"},
                {"subject": "cache", "level": "ok", "since": "2026-12-10T00:00:00Z"}
            ],
            "journal": {"tasks": [
                {"id": "task1", "state": {"phase": "waiting"}},
                {"id": "task2", "state": {"phase": "running"}}
            ]},
            "threads": [
                {"id": "t1", "session": "s1", "target": {"kind": "task", "id": "task1"}, "status": {"label": "Waiting"}},
                {"id": "t2", "session": "s2", "target": {"kind": "task", "id": "task9"}, "status": {"label": "Complete"}},
                {"id": "t3", "session": "s3", "target": {"kind": "document", "id": "doc1"}, "status": {"label": "Conversation"}}
            ],
            "sessions": [],
            "push_devices": 0,
            "panes": {"a": {}, "b": {}},
            "terminal_openings": [{}]
        })
    }

    #[test]
    fn zero_decisions_with_open_questions_stays_visible_with_drill_commands() {
        let lines = board_lines(&fixture(), "http://127.0.0.1:1/agent-company", "KEY");
        let all = lines.join("\n");
        assert!(all.contains("decisions 0 questions current 1"));
        assert!(all.contains("push devices 0"));
        assert!(all.contains("conditions attention 1 unknown 0 ok 1"));
        assert!(all.contains("blocked waiting_tasks 1 held 0"));
        assert!(all.contains("goal m1 Open goal met 2 work 1"));
        assert!(!all.contains("m2"));
        assert!(all.contains("sessions active 2 (bound, non-terminal task) registered 0"));
        assert!(all.contains("panes 2 terminal_openings 1"));
        assert!(
            lines[1..]
                .iter()
                .all(|line| line.contains("ac workspace show"))
        );
    }

    #[test]
    fn missing_optional_fields_print_as_unknown() {
        let mut view = fixture();
        view["push_devices"] = Value::Null;
        view["panes"] = Value::Null;
        view["terminal_openings"] = Value::Null;
        view["sessions"] = Value::Null;
        let lines = board_lines(&view, "E", "K");
        let all = lines.join("\n");
        assert!(all.contains("push devices 기록 없음"));
        assert!(all.contains("panes 기록 없음 terminal_openings 기록 없음"));
        assert!(all.contains("registered 기록 없음"));
    }

    #[test]
    fn accepted_threads_are_not_active_sessions() {
        let mut view = fixture();
        view["journal"]["tasks"][1]["state"]["phase"] = Value::String("accepted".into());
        // t2 points at task9 (unknown phase) and stays active; make it point at accepted task2.
        view["threads"][1]["target"]["id"] = Value::String("task2".into());
        let lines = board_lines(&view, "E", "K");
        assert!(lines.join("\n").contains("sessions active 1"));
    }
}
