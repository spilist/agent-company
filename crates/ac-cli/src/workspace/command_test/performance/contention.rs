use super::*;

#[test]
fn recovery_without_manage_authority_says_so_instead_of_closing_silently() {
    let (mut w, _, origin, series) = prepare("denied");
    install(&w, 5, &origin);
    let slow = latest(&series);
    let task = format!("ws-state-build-{}", slow["id"].as_str().unwrap());
    fs::remove_file(&series).unwrap();
    w.start();
    let whole = series.with_extension("whole");
    fs::write(&whole, slow.to_string()).unwrap();
    fs::rename(&whole, &series).unwrap();
    let drain = || {
        until("performance receipts", || {
            (latest(&series)["state"]["pending"] == json!([])).then_some(())
        })
    };
    drain();
    w.stop();
    let store = || rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let revoked = store()
        .execute(
            "UPDATE workspace_commissions SET document=json_set(document, '$.capabilities', json('[\"work\"]'))",
            [],
        )
        .unwrap();
    assert!(revoked > 0);
    install(&w, 0, &origin);
    let queued = latest(&series);
    assert_eq!(
        queued["state"]["pending"].as_array().unwrap().len(),
        1,
        "{queued}"
    );
    w.start();
    drain();
    let view = w.show();
    let said = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == task.as_str())
        .filter(|c| c["body"].as_str().unwrap().contains("no manage authority"))
        .count();
    assert_eq!(said, 1);
    let work = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task.as_str())
        .unwrap();
    assert_ne!(work["state"]["phase"], "cancelled");
}

#[test]
fn newer_bad_sample_rejects_an_old_recovery_cancellation() {
    let (mut w, _, origin, series) = prepare("superseded-recovery");
    install(&w, 5, &origin);
    let opening = latest(&series);
    let task = format!("ws-state-build-{}", opening["id"].as_str().unwrap());
    w.start();
    until("opening delivered", || {
        (latest(&series)["state"]["pending"] == json!([])).then_some(())
    });
    w.stop();
    install(&w, 0, &origin);
    let recovered = latest(&series);
    let event = recovered["state"]["pending"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["recovered"] == true)
        .unwrap();
    let close_key = format!("perf-close-{}", event["id"].as_str().unwrap());
    install(&w, 5, &origin);
    let after = latest(&series);
    assert!(after["state"]["active"].is_object());
    assert!(
        !after["state"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["recovered"] == true)
    );
    w.start();
    until("new evidence delivered", || {
        (latest(&series)["state"]["pending"] == json!([])).then_some(())
    });
    let view = w.show();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    let expected = thread["basis"]["task"]["expected"].clone();
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let mut refusal = w.http.post(format!("{}/api/commands", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .send_json(json!({"key":close_key,"command":{"operation":"cancel","task":task,"expected":expected,"reason":"Stale recovery"}})).unwrap();
    assert!(refusal.status().is_client_error());
    assert!(
        refusal
            .body_mut()
            .read_to_string()
            .unwrap()
            .contains("superseded")
    );
    let view = w.show();
    let work = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    assert_ne!(work["state"]["phase"], "cancelled");
}
