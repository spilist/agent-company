use crate::fresh_helpers::*;
use serde_json::{Value, json};
use std::{fs, path::Path};

fn capture(state: &Path, source: &Path, provider: &str, second: i64, text: &str) {
    hook_row(
        state,
        SESSION,
        provider,
        source.to_str(),
        Some(at(0) + second),
        text,
    );
}

fn codex(id: usize, text: &str, origin: &str) -> Value {
    json!({
        "type":"response_item", "timestamp":format!("2026-12-08T00:00:{id:02}.400Z"),
        "payload":{
            "type":"message", "role":"user", "id":format!("c-{id}"),
            "content":[{"type":"input_text","text":text}],
            "internal_chat_message_metadata_passthrough":{
                "content_item_metadata":[{"provenance":{"type":origin}}]
            }
        }
    })
}

#[test]
fn codex_preserves_all_receipts_across_context_and_compaction() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    let log = dir.path().join("codex.jsonl");
    deliveries(&store, &[]);
    let mut rows = vec![json!({"type":"session_meta", "payload":{"id": SESSION}})];
    let mut expected = Vec::new();
    for id in 1..=17 {
        if [1, 2, 10].contains(&id) {
            rows.push(codex(id, "context from provider", "harness"));
            continue;
        }
        let text = match id {
            5 => "Ω".repeat(586),
            7 | 8 => "repeat".into(),
            _ => format!("input {id}"),
        };
        if id == 9 {
            rows.push(json!({"type":"compacted", "payload":{"message":"compacted context"}}));
        }
        let second = if id == 3 {
            0
        } else if id == 17 {
            40
        } else {
            id as i64 + 1
        };
        rows.push(codex(id, &text, "user"));
        capture(&state, &log, "codex", second, &text);
        expected.push(
            json!({"event":format!("c-{id}"),"text":text,"time":rows.last().unwrap()["timestamp"]}),
        );
    }
    write_log(&log, &rows);
    let shown = status(&store, &state, SESSION);
    assert_eq!(shown["statements"].as_array().unwrap(), &expected);
    let fresh = &shown["freshness"];
    assert!(fresh["captured_later"].is_null());
    assert_eq!(fresh["captures"]["person"], 13);
    assert_eq!(fresh["captures"]["unmatched_ids"], json!([14]));
    capture(&state, &log, "codex", 41, "incomplete");
    let mut partial = fs::read(&log).unwrap();
    partial.extend_from_slice(b"{\"type\":");
    fs::write(&log, partial).unwrap();
    let shown = status(&store, &state, SESSION);
    assert_eq!(shown["statements"].as_array().unwrap(), &expected);
    let fresh = &shown["freshness"];
    assert!(fresh["captured_later"].is_null());
    assert!(fresh["unread"].to_string().contains("deferred bytes"));
    assert_eq!(fresh["captures"]["person"], 13);
    assert_eq!(fresh["captures"]["unmatched_ids"], json!([14, 15]));
    rows.push(codex(42, "incomplete", "user"));
    write_log(&log, &rows);
    let recovered = status(&store, &state, SESSION);
    assert_eq!(recovered["freshness"]["captured_later"], 0);
    assert_eq!(recovered["freshness"]["captures"]["person"], 15);
}

#[test]
fn claude_queued_and_direct_prompts_interleaved_with_deliveries() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    let log = dir.path().join("main.jsonl");
    let ids: Vec<_> = (0..322).map(|i| format!("delivery-{i}")).collect();
    deliveries(
        &store,
        &ids.iter()
            .map(|id| (id.as_str(), SESSION))
            .collect::<Vec<_>>(),
    );
    let mut rows = Vec::new();
    let mut expected = Vec::new();
    let mut receipts = open_hook(&state);
    let tx = receipts.transaction().unwrap();
    let mut sent = ids.iter();
    for i in 0..407 {
        let person = i % 4 == 0 && i / 4 < 85;
        let text = if person {
            format!("statement {}", i / 4)
        } else {
            notice(sent.next().unwrap())
        };
        let id = format!("e-{i}");
        let mut row = typed(SESSION, &id, 0, &text);
        if person {
            expected.push(id);
            if i / 4 >= 72 {
                row["type"] = json!("attachment");
                row["attachment"] = json!({"type":"queued_command","commandMode":"prompt","prompt":text,"origin":{"kind":"human"}});
                row.as_object_mut().unwrap().remove("message");
                row.as_object_mut().unwrap().remove("origin");
            }
        }
        row["timestamp"] = json!(format!("2026-12-08T00:{:02}:{:02}.123Z", i / 60, i % 60));
        let second = if i < 48 {
            i + 1
        } else if (340..386).contains(&i) {
            i - 20
        } else {
            i
        };
        tx.execute("INSERT INTO input_event(session,turn,text,provider,source,at) VALUES (?1,'t',?2,'claude',?3,?4)",
             rusqlite::params![SESSION, text, log.to_str(), at(0) + second]).unwrap();
        rows.push(row);
    }
    tx.commit().unwrap();
    write_log(&log, &rows);
    let shown = status(&store, &state, SESSION);
    assert_eq!(events(&shown), expected);
    let fresh = &shown["freshness"];
    assert_eq!(fresh["captured_later"], 0, "{fresh}");
    assert_eq!(fresh["captures"]["person"], 85);
    assert_eq!(fresh["captures"]["sent_by_ac"], 322);
    for i in 0..56 {
        capture(&state, &log, "claude", 500 + i, &format!("missing {i}"));
    }
    let unknown = status(&store, &state, SESSION);
    assert_eq!(events(&unknown), expected);
    let fresh = &unknown["freshness"];
    assert!(fresh["captured_later"].is_null());
    assert_eq!(fresh["captures"]["person"], 85);
    assert_eq!(fresh["captures"]["sent_by_ac"], 322);
    assert_eq!(
        fresh["captures"]["unmatched_ids"],
        json!((408..=463).collect::<Vec<_>>())
    );
    assert!(!fresh.to_string().contains("missing 0"));
}

fn observed(rows: &[Value], prompts: &[&str]) -> Value {
    let timed: Vec<_> = prompts.iter().map(|prompt| (5, *prompt)).collect();
    observed_at(rows, &timed)
}

fn observed_at(rows: &[Value], prompts: &[(i64, &str)]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    let log = dir.path().join("main.jsonl");
    deliveries(&store, &[]);
    write_log(&log, rows);
    for (second, prompt) in prompts {
        capture(&state, &log, "claude", *second, prompt);
    }
    status(&store, &state, SESSION)
}

#[test]
fn command_corrections_require_the_actual_arguments() {
    let old = "/demo before";
    let xml = |args: &str| {
        format!(
            "<command-message>demo</command-message>\n<command-name>/demo</command-name>\n<command-args>{args}</command-args>"
        )
    };
    for text in [
        old.to_string(),
        xml("before"),
        "<command-name>/demo</command-name>".into(),
        format!("{}\ntrailing", xml("after")),
    ] {
        let read = observed(&[typed(SESSION, "one", 5, &text)], &["/demo after"]);
        assert!(read["freshness"]["captured_later"].is_null(), "{read}");
    }
    let read = observed(
        &[
            typed(SESSION, "old", 5, old),
            typed(SESSION, "edit", 5, &xml("after")),
        ],
        &[old, "/demo after"],
    );
    assert_eq!(read["freshness"]["captured_later"], 0, "{read}");
    assert_eq!(events(&read), ["old", "edit"]);
}

#[test]
fn reordered_or_missing_inputs_are_not_current() {
    let a = typed(SESSION, "one", 5, "first");
    let b = typed(SESSION, "two", 5, "second");
    let rows = [a, b];
    let swapped = observed(&rows, &["second", "first"]);
    assert!(
        swapped["freshness"]["captured_later"].is_null(),
        "{swapped}"
    );
    let missing = observed(&rows, &["first", "middle", "second"]);
    assert_eq!(missing["freshness"]["captures"]["person"], 2);
    assert_eq!(
        missing["freshness"]["captures"]["unmatched_ids"],
        json!([2])
    );
    let repeated = observed(&rows, &["first", "second", "second"]);
    assert!(
        repeated["freshness"]["captured_later"].is_null(),
        "{repeated}"
    );
    let mut summary = typed(SESSION, "summary", 5, "compacted");
    summary["isCompactSummary"] = json!(true);
    let mut uncertain = typed(SESSION, "unowned", 5, "unowned");
    uncertain.as_object_mut().unwrap().remove("origin");
    let read = observed(
        &[rows[0].clone(), summary, uncertain],
        &["first", "compacted", "unowned"],
    );
    assert_eq!(events(&read), ["one"]);
    assert_eq!(
        read["freshness"]["captures"]["unmatched_ids"],
        json!([2, 3])
    );
}

#[test]
fn same_session_cannot_swap_receipts_between_source_paths() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    deliveries(&store, &[]);
    for (name, text, prompt) in [("left", "first", "second"), ("right", "second", "first")] {
        let log = dir.path().join(name);
        write_log(&log, &[typed(SESSION, name, 5, text)]);
        capture(&state, &log, "claude", 5, prompt);
    }
    let shown = status(&store, &state, SESSION);
    assert!(shown["freshness"]["captured_later"].is_null(), "{shown}");
}

#[test]
fn chronological_archive_respects_offsets_fractions_and_ingestion_ties() {
    let mut rows = Vec::new();
    for (id, date) in [
        ("one", "2026-12-08T09:00:05+09:00"),
        ("two", "2026-12-08T00:00:05Z"),
        ("three", "2026-12-08T00:00:05.001Z"),
        ("four", "2026-12-07T19:00:05.010-05:00"),
    ] {
        let mut row = typed(SESSION, id, 5, id);
        row["timestamp"] = json!(date);
        rows.push(row);
    }
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    let log = dir.path().join("main.jsonl");
    deliveries(&store, &[]);
    write_log(&log, &rows);
    for id in ["one", "two", "three", "four"] {
        capture(&state, &log, "claude", 5, id);
    }
    let read = status(&store, &state, SESSION);
    let history = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "history"])
        .arg(&store)
        .arg(SESSION)
        .env("HOME", &state)
        .env("XDG_STATE_HOME", &state)
        .output()
        .unwrap();
    assert!(history.status.success());
    let history: Value = serde_json::from_slice(&history.stdout).unwrap();
    let entries = history["entries"].as_array().unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry["event"]["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["one", "two", "three", "four"]
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry["sources"][0].get("path").is_none())
    );
    assert_eq!(events(&read), ["one", "two", "three", "four"]);
    assert_eq!(read["freshness"]["read_through"], rows[3]["timestamp"]);
    assert_eq!(read["freshness"]["captured_later"], 0);
}

#[test]
fn correction_around_compaction_keeps_its_source_and_requires_a_new_event() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = dir.path().join("store");
    let log = dir.path().join("main.jsonl");
    deliveries(&store, &[]);
    write_log(&log, &[typed(SESSION, "before", 1, "keep original")]);
    capture(&state, &log, "claude", 1, "keep original");
    assert_eq!(
        status(&store, &state, SESSION)["freshness"]["captured_later"],
        0
    );
    let mut summary = typed(SESSION, "compacted", 4, "corrected");
    summary["isCompactSummary"] = json!(true);
    let mut automated = typed(SESSION, "automated", 5, "automated");
    automated["origin"] = json!({"kind":"service"});
    write_log(&log, &[summary.clone(), automated.clone()]);
    capture(&state, &log, "claude", 5, "automated");
    capture(&state, &log, "claude", 6, "corrected");
    let pending = status(&store, &state, SESSION);
    assert_eq!(events(&pending), ["before"]);
    let freshness = &pending["freshness"];
    assert!(freshness["captured_later"].is_null());
    assert_eq!(freshness["captures"]["person"], 1);
    assert_eq!(freshness["captures"]["automated"], 1);
    assert_eq!(freshness["captures"]["unmatched_ids"], json!([3]));
    write_log(
        &log,
        &[summary, automated, typed(SESSION, "after", 19, "corrected")],
    );
    let recovered = status(&store, &state, SESSION);
    assert_eq!(events(&recovered), ["before", "after"]);
    assert_eq!(recovered["freshness"]["captured_later"], 0);
    assert_eq!(recovered["freshness"]["captures"]["person"], 2);
}

#[test]
fn wholly_disjoint_history_does_not_prove_a_replayed_sequence() {
    let rows = [
        typed(SESSION, "before", 1, "first"),
        typed(SESSION, "after", 2, "second"),
    ];
    let shown = observed_at(&rows, &[(301, "first"), (302, "second")]);
    assert_eq!(events(&shown), ["before", "after"]);
    assert!(shown["freshness"]["captured_later"].is_null());
    assert_eq!(
        shown["freshness"]["captures"]["unmatched_ids"],
        json!([1, 2])
    );
}

#[test]
fn a_late_repetition_after_a_partly_overlapping_history_stays_unknown() {
    let rows = [
        typed(SESSION, "before", 1, "first"),
        typed(SESSION, "after", 2, "again"),
    ];
    let shown = observed_at(&rows, &[(1, "first"), (301, "again")]);
    assert_eq!(events(&shown), ["before", "after"]);
    assert!(shown["freshness"]["captured_later"].is_null());
    assert_eq!(shown["freshness"]["captures"]["unmatched_ids"], json!([2]));
    assert_eq!(shown["freshness"]["captures"]["person"], 1);
    for second in [40, 28, 27, 3] {
        let shown = observed_at(&rows, &[(1, "first"), (second, "again")]);
        assert!(shown["freshness"]["captured_later"].is_null(), "{second}");
        assert_eq!(shown["freshness"]["captures"]["unmatched_ids"], json!([2]));
    }
    let shown = observed_at(&rows, &[(1, "first"), (2, "again")]);
    assert_eq!(shown["freshness"]["captured_later"], 0);
    assert_eq!(shown["freshness"]["captures"]["unmatched_ids"], json!([]));
}
