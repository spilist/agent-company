use super::*;

#[test]
fn a_paired_recovery_leaves_a_taken_task_to_main() {
    let (mut w, _, origin, series) = prepare("narrow");
    let history = std::fs::read_to_string(&series).unwrap();
    install_confirmation(&w, &[Duration::from_millis(850); 5], 850, 850, &origin);
    let row = latest(&series);
    assert_eq!(row["build"]["confirmation"]["reproduced"], false, "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
    std::fs::write(&series, &history).unwrap();
    std::fs::remove_file(w.store.join("runtime/current")).unwrap();
    install(&w, 5, &origin);
    let row = latest(&series);
    assert!(row["build"].get("confirmation").is_none(), "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
    std::fs::write(&series, history).unwrap();
    install(&w, 5, &origin);
    let task = format!("ws-state-build-{}", latest(&series)["id"].as_str().unwrap());
    w.start();
    let drained = || {
        until("performance receipts", || {
            (latest(&series)["state"]["pending"] == json!([])).then_some(())
        });
    };
    drained();
    let take = json!({"operation":"take","task":task,"expected":w.basis_for(&task)});
    w.apply("hold-incident", "worker-a", take);
    w.stop();
    let mut stored = latest(&series);
    let active = stored["state"]["active"].as_object_mut().unwrap();
    active.remove("opened_by_median");
    std::fs::write(&series, format!("{stored}\n")).unwrap();
    install(&w, 1, &origin);
    let row = latest(&series);
    let (median, first) = (
        row["ms"].as_f64().unwrap(),
        row["first_ms"].as_f64().unwrap(),
    );
    assert!(median < 825.0 && first > 825.0, "{row}");
    assert_eq!(row["state"]["pending"][0]["ms"], row["first_ms"], "{row}");
    assert_eq!(row["state"]["pending"][0]["recovered"], false, "{row}");
    install(&w, 0, &origin);
    let recovery = latest(&series)["state"]["pending"][1].clone();
    assert_eq!(recovery["paired"], true);
    w.start();
    drained();
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    let work = tasks.iter().find(|t| t["id"] == task).unwrap();
    assert_eq!(work["state"]["phase"], "running");
    let said = view["comments"].as_array().unwrap().iter().filter(|c| {
        let body = c["body"].as_str().unwrap();
        c["thread"] == task && body.contains("stays open for main to decide")
    });
    assert_eq!(said.count(), 1);
}
