use super::*;

#[test]
fn old_controller_notices_in_a_commander_opened_thread_are_hidden_from_the_commander() {
    let w = Workspace::new();
    let recent = main(&w);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let source: String = db
        .query_row(
            "SELECT source FROM workspace_comments WHERE thread=?1 AND actor='commander' ORDER BY sequence LIMIT 1",
            [&recent],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES('premortem-test',?1,'controller','Goal premortem hidden','2026-12-18T00:00:00.000Z',?2,'digest')",
        rusqlite::params![recent, source],
    )
    .unwrap();
    let commander = w.show();
    assert!(
        commander["comments"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["id"] != "premortem-test")
    );
    let worker = w.show_as("worker-b");
    assert!(
        worker["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "premortem-test")
    );
}

#[test]
fn told_ordinary_occurrence_does_not_return_recipient_routing() {
    let w = Workspace::new();
    let probe = Probe::new(&w, Some("worker-b"));
    conversation(&w, "ordinary-owner", "worker-b");
    probe.report(&w, 1);
    assert_eq!(posts(&w).len(), 1);
    let receipt = w.apply("ordinary-repeat", "probe", json!({
        "operation":"observe", "valid_seconds":22, "unknown_seconds":1,
        "settle_seconds":1, "readings":[{"subject":"probe unit", "level":"attention", "summary":"probing"}]
    }));
    let occurrences = &receipt["result"]["occurrences"];
    assert_eq!(occurrences["open"][0]["told"], true);
    assert!(occurrences.get("sessions").is_none());
    assert!(occurrences.get("conversations").is_none());
}

#[test]
fn an_untold_receipt_lists_only_sessions_with_their_own_conversation() {
    let w = Workspace::new();
    let probe = Probe::new(&w, None);
    conversation(&w, "ordinary-owner", "worker-b");
    probe.report(&w, 1);
    let receipt = w.apply("ownerless-repeat", "probe", json!({
        "operation":"observe", "valid_seconds":22, "unknown_seconds":1,
        "settle_seconds":1, "readings":[{"subject":"probe unit", "level":"attention", "summary":"probing"}]
    }));
    let occurrences = &receipt["result"]["occurrences"];
    assert_eq!(occurrences["open"][0]["told"], false);
    assert_eq!(occurrences["sessions"], json!(["worker-b"]));
}
