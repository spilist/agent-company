use super::*;
use crate::{slots, workspace::store};
use std::sync::mpsc::{Receiver, channel};

const LONG: Duration = Duration::from_secs(3600);
const SOON: Duration = Duration::from_secs(20);

fn in_a_child(run: impl FnOnce(&Path)) {
    let dir = tempfile::tempdir().unwrap();
    if std::env::var_os("AC_CLOCK_FIXTURE").is_some() {
        return run(dir.path());
    }
    let test = std::thread::current();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test.name().unwrap(), "--nocapture"])
        .env("AC_CLOCK_FIXTURE", "1")
        .env("AC_SLOTS", dir.path().join("slots"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && said.contains("1 passed"),
        "{child:?}"
    );
}

/// Runs a pass that never wants to look again by itself, and tells of each run.
fn resting(root: &Path, seconds: u64) -> Receiver<()> {
    store::initialize(root).unwrap();
    let app = Arc::new(super::super::compare_tests::app(root));
    let (ran, runs) = channel();
    every_beside("resting", seconds, app, "rest", move |_| {
        ran.send(()).unwrap();
        Ok(Some(Duration::MAX))
    });
    runs.recv_timeout(SOON).unwrap();
    runs
}

fn hold(owner: &str) -> std::path::PathBuf {
    let slots = slots::root().unwrap();
    let files = slots.join("1/tree/.worker/.ac");
    std::fs::create_dir_all(&files).unwrap();
    let state = json!({"slots":[{"generation":1,"holder":{"owner":owner,"since":1}}]});
    std::fs::write(slots.join("state.json"), state.to_string()).unwrap();
    files.join("worker.json")
}

#[test]
fn a_claim_in_this_process_ends_the_wait_at_once() {
    in_a_child(|root| {
        let runs = resting(root, LONG.as_secs());
        // The wait may not have begun yet, so the word is repeated until it is heard.
        hold("ar-1");
        let heard = (0..200).any(|_| {
            slots::moved();
            runs.recv_timeout(Duration::from_millis(100)).is_ok()
        });
        assert!(heard, "the loop slept on for its hour");
    });
}

#[test]
fn a_rest_ends_when_anything_the_resume_tick_reads_beside_the_store_changes() {
    in_a_child(|root| {
        std::fs::create_dir_all(root.join("credentials")).unwrap();
        let ledger = rusqlite::Connection::open(root.join("worker-resume.sqlite")).unwrap();
        ledger
            .execute_batch(
                "CREATE TABLE attempts(task TEXT,report TEXT,trigger TEXT,last TEXT,count INTEGER);
                 CREATE TABLE retry_after(task TEXT,report TEXT,trigger TEXT,deadline INTEGER,failures INTEGER);
                 CREATE TABLE peer_starts(name TEXT,task TEXT,host TEXT,generation INTEGER,state TEXT);
                 CREATE TABLE seat_state(key TEXT,value TEXT);",
            )
            .unwrap();
        let runs = resting(root, 1);
        let write = |sql: &str| {
            ledger.execute_batch(sql).unwrap();
        };
        write("INSERT INTO seat_state VALUES('reason','looked again')");
        let quiet = runs.recv_timeout(Duration::from_secs(3));
        assert!(quiet.is_err(), "the seat loop's own note is no news");
        let record = std::cell::RefCell::new(std::path::PathBuf::new());
        let changes: [(&str, &dyn Fn()); 7] = [
            ("a slot is held", &|| *record.borrow_mut() = hold("ar-1")),
            ("its worker record names the task", &|| {
                std::fs::write(&*record.borrow(), json!({"task":"t"}).to_string()).unwrap();
            }),
            ("a start is counted", &|| {
                write("INSERT INTO attempts VALUES('t','r','m','1',1)")
            }),
            ("a retry is set", &|| {
                write("INSERT INTO retry_after VALUES('t','r','m',9,1)")
            }),
            ("a peer reserves", &|| {
                write("INSERT INTO peer_starts VALUES('n','t','h',1,'reserved')")
            }),
            ("the pickup policy changes", &|| {
                std::fs::write(root.join("worker-pull.json"), "{}").unwrap();
            }),
            ("a reading waits to be cleared", &|| {
                std::fs::write(root.join("credentials/w.retained"), "").unwrap();
            }),
        ];
        for (what, change) in changes {
            change();
            assert!(runs.recv_timeout(SOON).is_ok(), "{what}");
        }
    });
}
