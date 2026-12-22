use super::*;

#[test]
fn a_paired_recovery_leaves_a_taken_task_to_main() {
    let (mut w, _, origin, series) = prepare("narrow");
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
    install(&w, 0, &origin);
    let recovery = latest(&series)["state"]["pending"][0].clone();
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
