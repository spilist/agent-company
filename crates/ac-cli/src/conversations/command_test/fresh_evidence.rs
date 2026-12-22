use crate::fresh_helpers::*;
use serde_json::{Value, json};
use std::path::Path;

fn stamp(second: i64) -> String {
    format!("2026-12-08T00:{:02}:{:02}.000Z", second / 60, second % 60)
}

fn person(uuid: &str, second: i64, text: &str) -> Value {
    let mut row = typed(SESSION, uuid, 0, text);
    row["timestamp"] = json!(stamp(second));
    row
}

fn notified(uuid: &str, second: i64, text: &str) -> Value {
    let mut row = person(uuid, second, text);
    row["origin"] = json!({"kind": "task-notification", "producer": "session-task"});
    row.as_object_mut().unwrap().remove("promptSource");
    row
}

fn meta(uuid: &str, second: i64, text: &str) -> Value {
    let mut row = person(uuid, second, text);
    row["isMeta"] = json!(true);
    row["promptSource"] = json!("system");
    row.as_object_mut().unwrap().remove("origin");
    row
}

fn unmarked(uuid: &str, second: i64, text: &str) -> Value {
    let mut row = person(uuid, second, text);
    for field in ["origin", "promptSource"] {
        row.as_object_mut().unwrap().remove(field);
    }
    row
}

fn absorbed(uuid: &str, queued_at: i64, delivery: &str, text: &str) -> Value {
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa",
        "isSidechain": false,
        "type": "attachment",
        "attachment": {
            "type": "queued_command", "prompt": text, "delivery_id": delivery,
            "commandMode": "task-notification",
            "origin": {"kind": "task-notification", "producer": "session-task"},
            "timestamp": stamp(queued_at)
        },
        "uuid": uuid, "timestamp": stamp(queued_at), "sessionId": SESSION,
        "userType": "external", "entrypoint": "cli"
    })
}

fn queue(operation: &str, second: i64, content: Option<&str>, delivery: Option<&str>) -> Value {
    let mut row = json!({
        "type": "queue-operation", "operation": operation,
        "timestamp": stamp(second), "sessionId": SESSION
    });
    if let Some(content) = content {
        row["content"] = json!(content);
    }
    if let Some(delivery) = delivery {
        row["deliveryId"] = json!(delivery);
        row["reason"] = json!("absorbed_mid_turn");
    }
    row
}

fn receipt(state: &Path, log: &Path, second: i64, text: &str) {
    hook_row(
        state,
        SESSION,
        "claude",
        log.to_str(),
        Some(at(0) + second),
        text,
    );
}

fn read_both(rows: &[Value], receipts: &[(i64, &str)]) -> (Value, String) {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    let log = dir.path().join("main.jsonl");
    deliveries(&store, &[]);
    write_log(&log, rows);
    for (second, text) in receipts {
        receipt(&state, &log, *second, text);
    }
    let output = ac(
        &store,
        &state,
        SESSION,
        &["--status", "--deliveries", store.to_str().unwrap()],
    );
    assert!(output.status.success());
    (
        serde_json::from_slice(&output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn read(rows: &[Value], receipts: &[(i64, &str)]) -> Value {
    read_both(rows, receipts).0
}

fn unknown(shown: &Value, ids: &[i64]) {
    let fresh = &shown["freshness"];
    assert!(fresh["captured_later"].is_null(), "{fresh}");
    assert_eq!(fresh["captures"]["unmatched_ids"], json!(ids), "{fresh}");
}

#[test]
fn source_marks_account_for_notifications_meta_rows_and_a_withdrawal() {
    let rows = [
        person("p-1", 1, "first"),
        queue("enqueue", 10, Some("<n1>"), None),
        queue("dequeue", 10, None, None),
        notified("n-1", 10, "<n1>"),
        queue("enqueue", 20, Some("<n2>"), None),
        queue("remove", 202, Some("<n2>"), Some("d-2")),
        absorbed("n-2", 20, "d-2", "<n2>"),
        meta("m-1", 300, "check"),
        meta("m-2", 1500, "check"),
        queue("enqueue", 1600, Some("draft"), None),
        queue("popAll", 1603, Some("draft"), None),
        person("p-2", 1610, "draft, corrected"),
    ];
    let receipts = [
        (1, "first"),
        (10, "<n1>"),
        (203, "<n2>"),
        (300, "check"),
        (1500, "check"),
        (1600, "draft"),
        (1610, "draft, corrected"),
    ];
    let (shown, stderr) = read_both(&rows, &receipts);
    assert_eq!(
        stderr,
        format!(
            "Session {SESSION}: captured prompt(s) [6] were withdrawn before delivery; the agent never received them.\n"
        )
    );
    assert_eq!(events(&shown), ["p-1", "p-2"]);
    let fresh = &shown["freshness"];
    assert_eq!(fresh["captured_later"], 0, "{fresh}");
    assert_eq!(fresh["unread"], json!([]));
    assert_eq!(fresh["captures"]["person"], 2);
    assert_eq!(fresh["captures"]["unmatched_ids"], json!([]));
    assert_eq!(
        fresh["captures"]["unarchived"],
        json!([
            {"id": 2, "evidence": "automated:task-notification"},
            {"id": 3, "evidence": "automated:task-notification"},
            {"id": 4, "evidence": "automated:meta"},
            {"id": 5, "evidence": "automated:meta"},
            {"id": 6, "evidence": "withdrawn"}
        ])
    );
    for text in ["first", "<n1>", "check", "draft"] {
        assert!(!fresh.to_string().contains(text), "{fresh}");
    }
}

#[test]
fn look_alikes_without_a_positive_mark_stay_unknown() {
    let shown = read(
        &[person("p-1", 1, "first"), unmarked("u-1", 10, "<n1>")],
        &[(1, "first"), (10, "<n1>")],
    );
    unknown(&shown, &[2]);
    let mut conflict = person("c-1", 10, "<n1>");
    conflict["promptSource"] = json!("system");
    let shown = read(
        &[person("p-1", 1, "first"), conflict],
        &[(1, "first"), (10, "<n1>")],
    );
    unknown(&shown, &[2]);
    let mut sidechain = notified("s-1", 10, "<n1>");
    sidechain["isSidechain"] = json!(true);
    let shown = read(
        &[person("p-1", 1, "first"), sidechain],
        &[(1, "first"), (10, "<n1>")],
    );
    unknown(&shown, &[2]);
}

#[test]
fn evidence_must_be_near_in_time_once_and_in_the_same_source() {
    let shown = read(
        &[person("p-1", 1, "first"), notified("n-1", 200, "<n1>")],
        &[(1, "first"), (10, "<n1>")],
    );
    unknown(&shown, &[2]);
    let shown = read(
        &[
            person("p-1", 1, "first"),
            queue("enqueue", 20, Some("<n2>"), None),
            absorbed("n-2", 20, "d-2", "<n2>"),
        ],
        &[(1, "first"), (203, "<n2>")],
    );
    unknown(&shown, &[2]);
    let shown = read(
        &[
            person("p-1", 1, "first"),
            queue("enqueue", 10, Some("<n1>"), None),
            queue("dequeue", 10, None, None),
            notified("n-1", 10, "<n1>"),
        ],
        &[(1, "first"), (10, "<n1>"), (11, "<n1>")],
    );
    unknown(&shown, &[3]);
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    let (main, other) = (
        dir.path().join("main.jsonl"),
        dir.path().join("other.jsonl"),
    );
    deliveries(&store, &[]);
    write_log(&main, &[person("p-1", 1, "first")]);
    write_log(
        &other,
        &[person("p-2", 5, "second"), notified("n-1", 10, "<n1>")],
    );
    receipt(&state, &main, 1, "first");
    receipt(&state, &main, 10, "<n1>");
    receipt(&state, &other, 5, "second");
    unknown(&status(&store, &state, SESSION), &[2]);
}

#[test]
fn only_a_lone_prompt_popped_back_undelivered_is_withdrawn() {
    let base = || vec![person("p-1", 1, "first")];
    let mut rows = base();
    rows.extend([
        queue("enqueue", 10, Some("draft"), None),
        queue("dequeue", 12, None, None),
    ]);
    unknown(&read(&rows, &[(1, "first"), (10, "draft")]), &[2]);
    let mut rows = base();
    rows.extend([
        queue("enqueue", 10, Some("draft"), None),
        queue("enqueue", 11, Some("more"), None),
        queue("popAll", 12, Some("draft\nmore"), None),
    ]);
    unknown(
        &read(&rows, &[(1, "first"), (10, "draft"), (11, "more")]),
        &[2, 3],
    );
    let mut rows = base();
    rows.extend([
        queue("enqueue", 10, Some("draft"), None),
        queue("popAll", 12, Some("draft"), None),
        unmarked("u-1", 14, "draft"),
    ]);
    unknown(&read(&rows, &[(1, "first"), (10, "draft")]), &[2]);
}

#[test]
fn the_window_includes_its_limit_and_tied_receipts_pair_once_each() {
    let accounted = |shown: &Value| {
        let fresh = &shown["freshness"];
        assert_eq!(fresh["captured_later"], 0, "{fresh}");
        fresh["captures"]["unarchived"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_i64().unwrap())
            .collect::<Vec<_>>()
    };
    for (record, receipt) in [(70, 10), (10, 70)] {
        let shown = read(
            &[person("p-1", 1, "first"), notified("n-1", record, "<n1>")],
            &[(1, "first"), (receipt, "<n1>")],
        );
        assert_eq!(accounted(&shown), [2]);
    }
    for (record, receipt) in [(71, 10), (10, 71)] {
        let shown = read(
            &[person("p-1", 1, "first"), notified("n-1", record, "<n1>")],
            &[(1, "first"), (receipt, "<n1>")],
        );
        unknown(&shown, &[2]);
    }
    let shown = read(
        &[
            person("p-1", 1, "first"),
            meta("m-1", 30, "check"),
            meta("m-2", 30, "check"),
        ],
        &[(1, "first"), (30, "check"), (30, "check")],
    );
    assert_eq!(accounted(&shown), [2, 3]);
}

#[test]
fn isolated_repeats_need_a_common_second_even_with_old_meta_evidence() {
    let old = person("old", 2, "again");
    let rows = std::slice::from_ref(&old);
    for second in [27, 3, 1] {
        let (shown, warning) = read_both(rows, &[(second, "again")]);
        unknown(&shown, &[1]);
        assert!(warning.contains("could not be matched"), "{warning}");
        assert_eq!(events(&shown), ["old"]);
    }
    assert_eq!(
        read(rows, &[(2, "again")])["freshness"]["captured_later"],
        0
    );
    let twin = [old, meta("meta", 3, "again")];
    for second in [27, 28] {
        unknown(&read(&twin, &[(second, "again")]), &[1]);
    }
}

#[test]
fn automated_rows_out_of_order_with_the_receipts_cannot_hide_a_new_prompt() {
    let first = || person("p-1", 10, "first");
    let shown = |rows: &[Value], receipts: &[(i64, &str)], id: i64| {
        let (shown, warning) = read_both(rows, receipts);
        unknown(&shown, &[id]);
        assert!(warning.contains("could not be matched"), "{warning}");
    };
    let before = [meta("m-1", 2, "check"), first()];
    shown(&before, &[(10, "first"), (27, "check")], 2);
    shown(
        &[person("p-0", 1, "zero"), before[0].clone(), first()],
        &[(1, "zero"), (10, "first"), (27, "check")],
        3,
    );
    shown(&before, &[(27, "check")], 1);
    shown(
        &[meta("m-1", 10, "check"), first()],
        &[(10, "first"), (27, "check")],
        2,
    );
    shown(
        &[
            person("p-0", 1, "zero"),
            meta("m-1", 12, "check"),
            person("p-1", 14, "first"),
        ],
        &[(1, "zero"), (10, "first"), (27, "check")],
        3,
    );
    shown(
        &[first(), meta("m-1", 30, "check")],
        &[(5, "check"), (10, "first")],
        1,
    );
    let current = read(
        &[first(), meta("m-1", 26, "check")],
        &[(10, "first"), (27, "check")],
    );
    assert_eq!(current["freshness"]["captured_later"], 0, "{current}");
}
