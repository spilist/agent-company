use super::{
    Event, history as read, import, preserved, replies,
    test_support::{SESSION, message, write_log},
};
use serde_json::{Value, json};
use std::fs;

#[test]
fn replies_respects_session_boundaries_joined_messages_and_missing_ids() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    assert!(replies(&store, "absent", &[]).unwrap().is_empty());
    let row = |s, kind, id, text, stop: Option<&str>| {
        json!({"type": kind, "uuid": id, "sessionId": s, "timestamp": "2026-12-08T00:00:01.000Z",
            "origin": {"kind": "human"},
            "message": {"stop_reason": stop, "content": [{"type": "text", "text": text}]}})
    };
    let joined = |id, text| {
        json!({"type": "attachment", "uuid": id, "sessionId": "main",
            "timestamp": "2026-12-08T00:00:01.000Z",
            "attachment": {"type": "queued_command", "commandMode": "prompt",
                "origin": {"kind": "human"}, "prompt": text}})
    };
    let save = |name, rows: &[Value]| {
        let path = dir.path().join(name);
        let body: String = rows.iter().map(|r| format!("{r}\n")).collect();
        fs::write(&path, body).unwrap();
        import("claude", &store, &[path]).unwrap()
    };
    let end = Some("end_turn");
    let other = [
        row("other", "user", "o1", "oq", None),
        row("other", "assistant", "oa1", "oa", end),
    ];
    let main = [
        row("main", "user", "u0", "q0", None),
        joined("j1", "b"),
        row("main", "assistant", "a1", "r1", end),
        joined("j2", "x"),
        joined("j3", "y"),
        row("main", "assistant", "a2", "r2", end),
        row("main", "user", "u1", "q1", None),
        row("main", "user", "u2", "q2", None),
        row("main", "assistant", "a3", "r3", end),
        row("main", "user", "u3", "open", None),
    ];
    save("other.jsonl", &other);
    save("main.jsonl", &main);
    let asked = ["u0", "j1", "j2", "j3", "u1", "u2", "u3"];
    let found = replies(&store, "main", &asked).unwrap();
    let got = |id| (&found[id].event[..], &found[id].text[..]);
    assert_eq!(found.len(), 5);
    assert_eq!(got("u0"), ("a1", "r1"));
    assert_eq!(got("j1"), ("a1", "r1"));
    assert_eq!(got("j2"), ("a2", "r2"));
    assert_eq!(got("j3"), ("a2", "r2"));
    assert_eq!(got("u2"), ("a3", "r3"));
    assert!(!found.contains_key("u1"));
    assert!(!found.contains_key("u3"));
    assert!(replies(&store, "main", &["missing"]).is_err());
}

#[test]
fn history_batches_sources_and_preserved_uses_bounded_snapshot_window() {
    let dir = tempfile::tempdir().unwrap();
    let (store, log) = (dir.path().join("store"), dir.path().join("source.jsonl"));
    let role = |i| if i == 3 { "assistant" } else { "user" };
    let mut records: Vec<_> = (0..6).map(|i| message(i, role(i), "m")).collect();
    records.push(message(2, "user", "m"));
    write_log(&log, &records[..3]);
    import("codex", &store, std::slice::from_ref(&log)).unwrap();
    write_log(&log, &records);
    let snap = import("codex", &store, std::slice::from_ref(&log))
        .unwrap()
        .remove(0)
        .snapshot;
    let full = read(&store, SESSION, None).unwrap();
    let n = read(&store, SESSION, Some("message-2")).unwrap();
    assert_eq!((n.first_event, n.total_events, n.entries.len()), (1, 6, 5));
    for (a, b) in full.entries[..5].iter().zip(&n.entries) {
        let ka: Vec<_> = a.sources.iter().map(|s| (&s.snapshot, s.line)).collect();
        let kb: Vec<_> = b.sources.iter().map(|s| (&s.snapshot, s.line)).collect();
        assert_eq!((&a.event.id, &ka), (&b.event.id, &kb));
        assert!(ka.windows(2).all(|w| w[0] <= w[1]));
    }
    let (orig, before, after) = preserved(&store, SESSION, "message-2", &snap).unwrap();
    let ids = |es: &[Event]| es.iter().map(|e| e.id.clone()).collect::<Vec<_>>();
    assert_eq!(orig.id, "message-2");
    assert_eq!(ids(&before), ["message-0", "message-1"]);
    assert_eq!(ids(&after), ["message-3", "message-4"]);
    let err = |s, id| preserved(&store, s, id, &snap).unwrap_err().to_string();
    assert!(err("absent", "message-2").contains("no preserved conversation for session absent"));
    assert!(err(SESSION, "message-3").contains("preserved user event"));
    assert!(err(SESSION, "missing").contains("preserved user event"));
}
