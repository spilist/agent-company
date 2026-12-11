use super::*;
use serde_json::json;

#[test]
fn candidate_needs_ready_untaken_unheld_unanswered_and_open_goal_routing_is_free() {
    let view = json!({
        "journal": {"tasks": [
            {"id": "wb-ready", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-taken", "state": {"phase": "ready", "generation": 1}, "current_sortie": "s1", "mission": "m1", "latest_report": null},
            {"id": "wb-held", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-asked", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-routed", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-main", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            {"id": "wb-ended", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
        ]},
        "threads": [
            {"id": "th-ready", "target": {"kind": "task", "id": "wb-ready"}, "session": null, "hold_seconds": 0},
            {"id": "th-taken", "target": {"kind": "task", "id": "wb-taken"}, "session": null, "hold_seconds": 0},
            {"id": "th-held", "target": {"kind": "task", "id": "wb-held"}, "session": null, "hold_seconds": 30},
            {"id": "th-asked", "target": {"kind": "task", "id": "wb-asked"}, "session": null, "hold_seconds": 0},
            {"id": "th-routed", "target": {"kind": "task", "id": "wb-routed"}, "session": "someone", "hold_seconds": 0},
            {"id": "th-main", "target": {"kind": "task", "id": "wb-main"}, "session": "main-1", "hold_seconds": 0},
            {"id": "th-ended", "target": {"kind": "task", "id": "wb-ended"}, "session": "ghost-1", "hold_seconds": 0},
        ],
        "sessions": [
            {"id": "someone"},
            {"id": "main-1"},
        ],
        "questions": [
            {"current": true, "answer": null, "thread": "th-asked", "affects": []},
        ],
        "goals": [
            {"mission": "m1", "work": [
                {"task": "wb-ready", "undecided": false},
                {"task": "wb-taken", "undecided": false},
                {"task": "wb-held", "undecided": false},
                {"task": "wb-asked", "undecided": false},
                {"task": "wb-routed", "undecided": false},
                {"task": "wb-main", "undecided": false},
                {"task": "wb-ended", "undecided": false},
            ]},
        ],
    });
    // Routing to main, nobody, or an unregistered (ended) session does not block a start.
    // Routing to a live someone does.
    assert_eq!(
        candidates(&view, "main-1"),
        vec!["wb-ended", "wb-main", "wb-ready"]
    );
}

#[test]
fn seat_act_disabled_never_starts_even_with_work() {
    assert_eq!(
        generated::seat_act(false, false, true, true),
        generated::SeatAct::Idle
    );
}

#[test]
fn landing_outranks_start() {
    assert_ne!(
        generated::seat_act(true, true, true, true),
        generated::SeatAct::Start
    );
    assert_eq!(
        generated::seat_act(true, false, true, true),
        generated::SeatAct::Start
    );
}

fn landing_view(count: usize) -> Value {
    let tasks: Vec<Value> = (0..count)
        .map(|i| {
            json!({
                "id": format!("reported-{i}"),
                "state": {"phase": "reported"},
                "latest_report": format!("report-{i}"),
                "reports": [{"id": format!("report-{i}"), "outcome": "delivered", "commit": "abc"}],
            })
        })
        .collect();
    json!({"journal": {"tasks": tasks}})
}

#[test]
fn only_more_than_two_awaiting_reports_block_starts() {
    assert_eq!(landing_count(&landing_view(0)), 0);
    assert_eq!(landing_count(&landing_view(2)), 2);
    assert_eq!(landing_count(&landing_view(3)), 3);
    // Not latest, or already non-reported, never blocks.
    let stale = json!({"journal": {"tasks": [
        {"id": "x", "state": {"phase": "reported"}, "latest_report": "old",
         "reports": [{"id": "new", "outcome": "delivered", "commit": "abc"}]},
    ]}});
    assert_eq!(landing_count(&stale), 0);
}
