use super::worker_roots_test::{claim_at, has, marker_for, pass_at, project, release_at, seed_rows, shown, token_at};
use super::*;

const OWNERLESS: &str = "Worker w5 ownerless change";
const BLOCKED: &str = "Worker w5 exit blocked";
const SIBLING: &str = "Worker w6 ownerless change";

#[test]
fn retract_ends_only_the_named_occurrence_and_a_retry_is_harmless() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    w.apply(
        "rows",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"A","level":"attention","summary":"first"},
            {"subject":"B","level":"attention","summary":"second"},
            {"subject":"C","level":"ok","summary":"third"}
        ]}),
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let open = |subject: &str| -> i64 {
        db.query_row("SELECT COUNT(*) FROM workspace_occurrences WHERE source=?1 AND subject=?2 AND ended_at IS NULL", [STARTER, subject], |row| row.get(0)).unwrap()
    };
    assert_eq!((open("A"), open("B")), (1, 1));
    let before = shown(&w, STARTER, "B");
    let edit = json!({"operation":"observe","valid_seconds":3600,
        "edit_reading":{"reporter":STARTER,"report_sequence":w.show_as(STARTER)["own_report_sequence"],"present":true},
        "readings":[{"subject":"B","level":"attention","summary":"changed"}]});
    let retract = |subjects: Value| json!({"operation":"retract","subjects":subjects});
    let many: Vec<_> = (0..51).map(|i| format!("S{i}")).collect();
    refused(w.command("many", STARTER, retract(json!(many))), "at most 50 readings");
    refused(w.command("dup", STARTER, retract(json!(["A", "A"]))), "appears once");
    let one = w.apply("one", STARTER, retract(json!(["A"])));
    assert_eq!(one["result"]["removed"], json!(["A"]), "{one}");
    assert!(!has(&w, STARTER, "A"));
    assert_eq!((open("A"), open("B")), (0, 1));
    assert_eq!(shown(&w, STARTER, "B"), before);
    assert!(has(&w, STARTER, "C"));
    for (key, subjects) in [("two", json!(["A"])), ("none", json!([]))] {
        let again = w.apply(key, STARTER, retract(subjects));
        assert_eq!(again["result"]["removed"], json!([]), "{again}");
    }
    // A and B were on the same report. Only B remains editable.
    let mut removed = edit.clone();
    removed["readings"][0]["subject"] = json!("A");
    refused(w.command("removed", STARTER, removed), "report changed");
    let receipt = w.apply("edit", STARTER, edit.clone());
    assert_eq!(w.apply("edit", STARTER, edit), receipt);
    assert!(!has(&w, STARTER, "A"));
    assert_eq!(shown(&w, STARTER, "B")["summary"], "changed");
    assert_eq!(shown(&w, STARTER, "C")["summary"], "third");
}

#[test]
fn a_hand_released_worker_keeps_its_rows_until_a_pass_and_no_record_or_late_report_misleads_it() {
    let (w, stand, root) = fixture();
    project(&w, &root);
    let slots = root.join("slots");
    let home = slots.join("1");
    let shell = json!({"session_id":null,"pid":77,"started":5,"cwd":home});
    stand.set(vec![pane("%5", "shell", "thread-9", "running", shell)]);
    let started = begin(&w, "w5", "codex", "%1").output().unwrap();
    assert!(started.status.success(), "{}", String::from_utf8_lossy(&started.stderr));
    let poisoned = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    poisoned.set_nonblocking(true).unwrap();
    let path = home.join("tree/.worker/.ac/worker.json");
    let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    record["endpoint"] = json!(format!("http://{}/agent-company", poisoned.local_addr().unwrap()));
    record["acting"] = json!("../commander");
    record["store"] = json!(w.store);
    std::fs::write(&path, record.to_string()).unwrap();
    assert!(pass_at(&w, "w5", &slots).status.success());

    let w6 = claim_at(&slots, root.join("project").to_str().unwrap(), "w6");
    let mark = marker_for(&slots, &token_at(&slots, "w5"));
    seed_rows(&w, &[
        (OWNERLESS, format!("left behind{mark}")),
        (BLOCKED, format!("blocked{mark}")),
        (SIBLING, format!("sibling{}", marker_for(&slots, &w6))),
    ]);
    let foreign = shown(&w, "worker-a", BLOCKED);
    let _ = pass_at(&w, "w6", &slots);
    assert!(has(&w, STARTER, OWNERLESS) && has(&w, STARTER, SIBLING), "both still hold a slot");

    stand.set(vec![]);
    let released = release_at(&slots, "w5");
    assert!(released.status.success(), "{}", String::from_utf8_lossy(&released.stderr));
    assert!(has(&w, STARTER, BLOCKED), "rows stand until the next pass");
    let _ = pass_at(&w, "w6", &slots);
    assert!(!has(&w, STARTER, OWNERLESS) && !has(&w, STARTER, BLOCKED));
    assert!(has(&w, STARTER, SIBLING) && has(&w, STARTER, "Heartbeat"));
    assert_eq!(shown(&w, "worker-a", OWNERLESS)["summary"], "belongs to another reporter");
    assert_eq!(shown(&w, "worker-a", BLOCKED), foreign);
    let followed = poisoned.accept().unwrap_err();
    assert_eq!(followed.kind(), std::io::ErrorKind::WouldBlock, "nothing follows the slot's record");

    // A late whole-set observe can restore the very same bytes. Deliver the
    // actual sweep command again, under a new key, after the replacement.
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let command: String = db.query_row(
        "SELECT json_extract(request,'$.command') FROM workspace_requests
         WHERE json_extract(request,'$.command.operation')='retract' ORDER BY sequence DESC LIMIT 1",
        [], |row| row.get(0),
    ).unwrap();
    let mut command: Value = serde_json::from_str(&command).unwrap();
    command["subjects"] = json!([OWNERLESS]);
    w.apply("late", STARTER, json!({"operation":"observe","valid_seconds":3600,"readings":[
        {"subject":OWNERLESS,"level":"attention","summary":format!("left behind{mark}")}
    ]}));
    let late = shown(&w, STARTER, OWNERLESS);
    refused(w.command("delayed", STARTER, command), "no longer current");
    assert_eq!(shown(&w, STARTER, OWNERLESS), late);
    let _ = pass_at(&w, "w6", &slots);
    assert!(!has(&w, STARTER, OWNERLESS), "following sweep clears it again");
}

#[test]
fn idle_tick_with_zero_holders_still_retracts_via_server_timer() {
    let (mut w, _stand, root) = fixture();
    project(&w, &root);
    let slots = root.join("slots");
    let mark = marker_for(&slots, &claim_at(&slots, root.join("project").to_str().unwrap(), "w5"));
    seed_rows(&w, &[
        (OWNERLESS, format!("left behind{mark}")),
        (BLOCKED, format!("blocked{mark}")),
    ]);
    assert!(release_at(&slots, "w5").status.success());
    assert!(has(&w, STARTER, OWNERLESS) && has(&w, STARTER, BLOCKED));
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
    until("the idle timer's sweep", || {
        (!has(&w, STARTER, OWNERLESS) && !has(&w, STARTER, BLOCKED)).then_some(())
    });
    assert!(has(&w, STARTER, "Heartbeat"));
    assert!(has(&w, "worker-a", OWNERLESS));
}
