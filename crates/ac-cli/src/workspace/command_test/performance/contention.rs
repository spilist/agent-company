use super::*;

#[test]
fn shared_slowdown_does_not_open_state_build_work() {
    let (w, _, origin, series) = prepare("contention");
    install_confirmation(&w, 850, 850, 850, &origin);
    let row = latest(&series);
    assert_eq!(row["build"]["confirmation"]["reproduced"], false, "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
}

#[test]
fn missing_previous_release_is_unconfirmed_not_an_installation_failure() {
    let (w, _, origin, series) = prepare("unconfirmed");
    fs::remove_file(w.store.join("runtime/current")).unwrap();
    install(&w, 850, &origin);
    let row = latest(&series);
    assert!(row["build"].get("confirmation").is_none(), "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
}

#[test]
fn recovery_without_manage_authority_says_so_instead_of_closing_silently() {
    let (mut w, _, origin, series) = prepare("denied");
    install(&w, 850, &origin);
    let slow = latest(&series);
    let task = format!("ws-state-build-{}", slow["id"].as_str().unwrap());
    fs::remove_file(&series).unwrap();
    w.start();
    fs::write(&series, slow.to_string()).unwrap();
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
