use super::board_text::board_lines;
use serde_json::{Value, json};

fn fixture() -> Value {
    json!({
        "actor": "main",
        "idle_offer": {"observed_at": "2026-12-11T00:00:00Z", "held": [], "goals": []},
        "main_brief": {"main_session": "s1"},
        "decisions": [],
        "waiting": [{"kind":"work","task":"task1","session":"s1","phase":"waiting","title":"My waiting title"}],
        "questions": [
            {"id": "q1", "thread": "t1", "current": true, "state": "waiting", "respondent": "commander", "recorded_at": "2026-12-10T23:01:00Z"},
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
            {"id": "t1", "session": "s1", "target": {"kind": "task", "id": "task1"}, "status": {"label": "Waiting", "also_needs_me": true}},
            {"id": "t2", "session": "s2", "target": {"kind": "task", "id": "task9"}, "status": {"label": "Complete"}},
            {"id": "t3", "session": "s3", "target": {"kind": "document", "id": "doc1"}, "status": {"label": "Conversation"}}
        ],
        "sessions": [],
        "push_devices": 0,
        "push_decisions": 0,
        "push_delivery": {"retrying":1,"uncertain":2,"rejected":3},
        "panes": {"a": {}, "b": {}},
        "terminal_openings": [{}]
    })
}

#[test]
fn zero_decisions_with_open_questions_stays_visible_with_short_drills() {
    let lines = board_lines(&fixture(), "http://127.0.0.1:1/agent-company", "KEY");
    let all = lines.join("\n");
    assert!(all.contains("decisions 0 questions current 1"));
    assert!(all.contains("promise findings 0"));
    assert!(all.contains("question q1 respondent commander state waiting waited 59m"));
    assert!(!all.contains("question q2"));
    assert!(all.contains("needs me also 1"));
    assert!(all.contains("thread t1 session s1 Waiting"));
    assert!(all.contains(
        "push devices 0 decision-enabled 0 retrying 1 uncertain 2 rejected (all time) 3"
    ));
    assert!(all.contains("conditions attention 1 unknown 0 ok 1"));
    assert!(all.contains("waiting 1 '.waiting'"));
    assert!(all.contains("held 0 '.idle_offer.held'"));
    assert!(all.contains("waiting task1 session s1 My waiting title"));
    assert!(!all.contains("waiting task1 waiting"));
    assert!(all.contains("goal m1 Open goal met 2 work 1"));
    assert!(!all.contains("m2"));
    // t1 (s1, main) and t2 (s2, worker) are both non-terminal active.
    assert!(
        all.contains("active workers 1 threads 1 sessions, main 1 threads 1 sessions registered 0")
    );
    assert!(all.contains("sessions unclosed 0 threads 0 sessions pane 0"));
    assert!(all.contains("sessions unknown 0 threads"));
    assert!(!all.contains("unknown task"));
    assert!(all.contains("panes 0 live (2 thread keys) terminal_openings 1"));
    assert!(lines.last().unwrap().starts_with("omitted:"));
    // Header prints the full show command once.
    assert!(lines[0].starts_with("situation board viewer"));
    assert!(lines[1].starts_with("show: ac workspace show "));
    assert!(lines[1].contains("| jq '...'"));
    // Only the header carries the full command; summaries carry the quoted filter.
    assert!(
        lines[2..]
            .iter()
            .filter(|line| line.contains("ac workspace show"))
            .count()
            == 0
    );
    assert!(lines[2].contains("'.decisions'"));
}

#[test]
fn home_lines_read_one_projection_without_message_body_or_installed_hash() {
    let mut view = fixture();
    view["home"] = json!({
        "promises": [
            {"id":"p1","thread":"t1","actor":"s1","body":"a promise body that board text must not print","deadline":"2026-12-01T00:00:00Z","overdue":true},
            {"id":"p2","thread":"t1","actor":"s1","body":"another body","deadline":"2099-01-01T00:00:00Z","overdue":false}
        ],
        "recent": {"mission":"m1","task":"task0","title":"Latest accepted change","thread":"t1","at":"2026-12-11T00:00:00Z","by":"s1"},
        "goals": [{"mission":"m1","repository":"ac","title":"Open goal","closed":false,"met":2,"total":3,"last":{"mission":"m1","task":"task0","title":"Latest accepted change","thread":"t1","at":"2026-12-11T00:00:00Z","by":"s1"},"latest_known":true,"open":4,"working":1,"ready":1,"reported":1,"waiting":1,"held":0,"queued":0,"more":0}],
        "blocked": [{"mission":"m1","goal_title":"Open goal","task":"task9","title":"Blocked task","thread":"t1","state":"on_hold","reason":"Gate failed · not queued · verify again · fail","who":"judge-a","main":false,"former":false,"since":"2026-12-11T00:00:00Z"}],
        "stalled": {"main_missing":false,"wip_full":true,"wip_open":5,"wip_limit":5,"conditions_attention":1,"conditions_unknown":0,"conditions_board":"area:ac:company"},
        "installed": {"rev":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","confirmed":true}
    });
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains("promises open 2 overdue 1"));
    assert!(all.contains("promise p1 thread t1 due 2026-12-01T00:00:00Z overdue true"));
    assert!(all.contains("recent Latest accepted change thread t1 at 2026-12-11T00:00:00Z"));
    assert!(all.contains("goal m1 Open goal met 2 of 3 accepted working 1 ready 1 reported 1 waiting 1 held 0 queued 0 open 4 last Latest accepted change"));
    assert!(all.contains("blocked 1"));
    assert!(all.contains(
        "blocked on_hold task9 Blocked task thread t1 since 2026-12-11T00:00:00Z who judge-a main false former false reason Gate failed · not queued · verify again · fail"
    ));
    assert!(all.contains("stalled wip full 5/5"));
    assert!(all.contains("stalled conditions attention 1 unknown 0"));
    assert!(!all.contains("a promise body that board text must not print"));
    assert!(!all.contains("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
    assert!(!all.contains("Accepted does not mean installed"));
    assert!(all.contains("state-build 기록 없음"));
}

#[test]
fn missing_optional_fields_print_as_unknown() {
    let mut view = fixture();
    view["push_devices"] = Value::Null;
    view["push_decisions"] = Value::Null;
    view["push_delivery"] = Value::Null;
    view["panes"] = Value::Null;
    view["terminal_openings"] = Value::Null;
    view["sessions"] = Value::Null;
    let lines = board_lines(&view, "E", "K");
    let all = lines.join("\n");
    assert!(all.contains("push devices 기록 없음 decision-enabled 기록 없음 retrying 기록 없음"));
    assert!(all.contains("sessions unclosed 기록 없음 (panes not observed)"));
    assert!(
        all.contains(
            "sessions unknown 0 threads (terminal task, pane not observed, main excluded)"
        )
    );
    assert!(all.contains("panes 기록 없음 terminal_openings 기록 없음"));
    assert!(all.contains("registered 기록 없음"));
}

#[test]
fn null_main_session_fails_closed_not_zero() {
    let mut view = fixture();
    view["main_brief"]["main_session"] = Value::Null;
    view["threads"][2] = json!({"id":"t3","session":"s2","target":{"kind":"task","id":"task2"}});
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains("active 3 threads 2 sessions (main unknown)"));
    assert!(all.contains("sessions unclosed 기록 없음 (main unknown)"));
    assert!(all.contains("sessions unknown 기록 없음 (main unknown)"));
}

#[test]
fn empty_panes_object_is_a_claim_of_zero() {
    let mut view = fixture();
    view["panes"] = json!({});
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains("sessions unclosed 0 threads 0 sessions pane 0"));
    assert!(all.contains("panes 0 live (0 thread keys)"));
}

#[test]
fn accepted_threads_are_not_active_sessions() {
    let mut view = fixture();
    view["journal"]["tasks"][1]["state"]["phase"] = Value::String("accepted".into());
    // t2 points at task9 (unknown phase) and stays active; make it point at accepted task2.
    view["threads"][1]["target"]["id"] = Value::String("task2".into());
    let all = board_lines(&view, "E", "K").join("\n");
    // Only t1 (main, waiting task1) stays active.
    assert!(all.contains("active workers 0 threads 0 sessions, main 1 threads 1 sessions"));
    // No pane key for t2: terminal and bound but not shown, never "closed".
    // t2 is worker s2, so it lands in unknown (one count line, no item lines).
    assert!(all.contains("sessions unclosed 0 threads"));
    assert!(all.contains("sessions unknown 1 threads"));
    assert!(!all.contains("unknown task2 session s2 t2"));
}

#[test]
fn only_a_finished_worker_with_a_visible_pane_is_unclosed() {
    let mut view = fixture();
    view["journal"]["tasks"][0]["state"]["phase"] = json!("accepted");
    view["journal"]["tasks"][1]["state"]["phase"] = json!("accepted");
    view["journal"]["tasks"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"task3","state":{"phase":"cancelled"}}));
    view["threads"][2] = json!({"id":"t3","session":"s2","target":{"kind":"task","id":"task3"}});
    view["threads"][1]["target"]["id"] = json!("task2");
    view["panes"] = json!({
        "t1": {"host": "h", "pane": "%87"},
        "t2": {"host": "h", "pane": "%9"},
        "t3": {"host": "h", "pane": "%9"},
        "tx": {"host": "h", "pane": "%7"}
    });
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains("sessions unclosed 2 threads 1 sessions pane 1"));
    assert!(all.contains("unclosed task2 session s2 t2 %9"));
    assert!(all.contains("unclosed task3 session s2 t3 %9"));
    assert!(!all.contains("unclosed task1 session s1 t1"));
    assert!(all.contains("sessions unknown 0 threads"));
}

#[test]
fn older_server_does_not_imply_an_empty_board() {
    let mut view = fixture();
    view.as_object_mut().unwrap().remove("waiting");
    assert!(
        board_lines(&view, "E", "K")
            .join("\n")
            .contains("waiting unknown")
    );
}

#[test]
fn future_and_missing_timestamps_have_fixed_waited() {
    let mut view = fixture();
    view["questions"][0]["recorded_at"] = Value::String("2026-12-12T00:00:00Z".into());
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains("question q1 respondent commander state waiting waited 0m"));
    let mut view = fixture();
    view["questions"][0]["recorded_at"] = Value::Null;
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains("question q1 respondent commander state waiting waited 기록 없음"));
    let mut view = fixture();
    view["questions"][0]["recorded_at"] = Value::String("2026-12-09T23:00:00Z".into());
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains("waited 1d 1h"));
}

#[test]
fn question_cap_keeps_oldest_and_shows_tailnet() {
    let mut view = fixture();
    let tail = json!({"id": "question-tailnet-move-2-20261211", "thread": "t1", "current": true, "state": "waiting", "respondent": "commander", "recorded_at": "2026-12-01T00:00:00Z"});
    let mut questions = vec![tail];
    for i in 1..=13 {
        questions.push(json!({"id": format!("qx{i}"), "thread": "t1", "current": true, "state": "waiting", "respondent": "commander", "recorded_at": format!("2026-12-10T01:{i:02}:00Z")}));
    }
    view["questions"] = Value::Array(questions);
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(all.contains(
        "question question-tailnet-move-2-20261211 respondent commander state waiting waited"
    ));
    assert!(all.contains("... 2 more"));
}

#[test]
fn gate_line_counts_and_names_latest_delivered_per_task() {
    let mut view = fixture();
    view["journal"]["tasks"] = json!([
        {"id": "task1", "state": {"phase": "reported"}, "reports": [
            {"id": "r1", "outcome": "delivered", "gate": {"status": "pass", "observation": "make verify passed"}},
            {"id": "r2", "outcome": "delivered", "gate": {"status": "fail", "observation": "make verify failed"}},
            {"id": "r2w", "outcome": "waiting", "gate": null}
        ]},
        {"id": "task2", "state": {"phase": "reported"}, "reports": [
            {"id": "r3", "outcome": "delivered", "gate": {"status": "not_run", "observation": "no gate"}},
            {"id": "r4", "outcome": "delivered", "gate": null}
        ]},
        {"id": "task3", "state": {"phase": "accepted"}, "reports": [
            {"id": "r5", "outcome": "delivered", "gate": {"status": "fail", "observation": "old accepted failure"}}
        ]},
        {"id": "task4", "state": {"phase": "ready"}, "reports": []},
        {"id": "task5", "state": {"phase": "reported"}, "reports": [
            {"id": "r6", "outcome": "delivered", "gate": {"status": "not_run", "observation": "no gate"}}
        ]}
    ]);
    let all = board_lines(&view, "E", "K").join("\n");
    // task1: newest delivered is the fail; the wait row does not overwrite it.
    // task2: newest delivered has no gate row, so absent. task3 is terminal.
    // task4 has no delivered report, so it is uncounted rather than absent.
    assert!(
        all.contains("gate pass 0 fail 1 not_run 1 absent 1"),
        "{all}"
    );
    assert!(all.contains("gate_fail task1 r2"), "{all}");
    assert!(all.contains("gate_not_run task5 r6"), "{all}");
    assert!(
        !all.contains("r5"),
        "accepted history must not surface: {all}"
    );
}

#[test]
fn gate_cap_drill_excludes_terminal_tasks() {
    let mut tasks = Vec::new();
    for i in 0..14 {
        tasks.push(json!({
            "id": format!("fail{i}"), "state": {"phase": "reported"},
            "reports": [{"id": format!("r{i}"), "outcome": "delivered", "gate": {"status": "fail", "observation": "x"}}]
        }));
    }
    tasks.push(json!({
        "id": "done", "state": {"phase": "cancelled"},
        "reports": [{"id": "rdone", "outcome": "delivered", "gate": {"status": "fail", "observation": "x"}}]
    }));
    let mut view = fixture();
    view["journal"]["tasks"] = Value::Array(tasks);
    let all = board_lines(&view, "E", "K").join("\n");
    assert!(
        all.contains("... 2 more"),
        "cap hides two named lines: {all}"
    );
    let summary = all.lines().find(|l| l.starts_with("gate pass ")).unwrap();
    let query = summary.split_once('\'').unwrap().1.trim_end_matches('\'');
    assert!(query.contains(r#"["accepted","cancelled"] | index($p)) | not"#));
    assert!(query.contains(r#"last(.reports[]? | select(.outcome == "delivered"))"#));
    assert!(all.contains(&format!(
        r#"... 2 more '{query} | select(.gate == "fail" or .gate == "not_run")'"#
    )));
}

#[test]
fn open_promise_findings_show_source_command_and_exclude_closed_findings() {
    let mut view = fixture();
    view["promise_findings"] = json!([
        {"id":"f1","status":"open","thread":"t1","probability":0.91,"evaluator":"eval-1","source_text":"Please fix it.","command":"ac workspace promise t1 'I will fix it' 2026-12-26T00:00:00Z --source c1","utterance_text":"I will fix it."},
        {"id":"f2","status":"dismissed","thread":"t2","probability":0.9,"evaluator":"eval-1","source_text":"x","command":null,"utterance_text":"y"}
    ]);
    let lines = board_lines(&view, "E", "K");
    let all = lines.join("\n");
    assert!(all.contains("promise findings 1"));
    assert!(all.contains("finding f1 thread t1 probability 0.91 evaluator eval-1 source Please fix it. command ac workspace promise"));
    assert!(!all.contains("finding f2"));
}
