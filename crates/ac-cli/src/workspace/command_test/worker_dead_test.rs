use super::*;
use super::{worker_exit_test::Worker, worker_roots_test::shown};
use std::fs;

#[test]
fn a_dead_taken_worker_keeps_its_unsaved_change_then_releases_and_returns_its_task_to_ready() {
    let phase = |w: &Workspace| w.show()["journal"]["tasks"][0]["state"]["phase"].clone();
    for window_left in [false, true] {
        let mut worker = Worker::taken();
        let subject = "Worker w5 ownerless change";
        let left = worker.home.join("tree/left.txt");
        fs::write(&left, "").unwrap();
        worker.stand.set(vec![]);
        assert_eq!(phase(&worker.w), "running");
        worker.quit();
        assert_eq!(pass(&worker.w), "left_work");
        assert!(worker.files.exists(), "dirty slot is kept");
        assert!(worker.w.credential("w5").exists(), "credential is kept while dirty");
        assert_eq!(shown(&worker.w, STARTER, subject)["level"], "attention");
        assert_eq!(phase(&worker.w), "running", "dirty task is not returned to ready");

        fs::remove_file(left).unwrap();
        worker.stand.set(if window_left { vec![worker.shell.clone()] } else { vec![] });
        // Releasing a registered worker requires no seat attribution.
        fs::write(worker.w.store.join("worker-resume.sqlite"), b"not a database").unwrap();
        fs::write(worker.w.credential("w5"), "w5:stale").unwrap();
        assert_eq!(pass(&worker.w), "released");
        assert_eq!(phase(&worker.w), "ready", "dead taken work returns to ready");
        let view = worker.w.show();
        let grant = view["grants"].as_array().unwrap().iter().find(|g| g["id"] == "w5-grant");
        assert!(grant.unwrap()["revoked_at"].is_string(), "grant is revoked on reclaim");
        assert!(shown(&worker.w, STARTER, subject).is_null());
        assert!(!worker.w.credential("w5").exists(), "credential is removed on reclaim");
        assert!(!worker.files.exists(), "worker record is removed on release");
    }
}
