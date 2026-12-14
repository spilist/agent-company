use super::{Workspace, run};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

pub(super) fn wait(root: &Path, phase: &str, check: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(40);
    while !check() {
        assert!(
            Instant::now() < until,
            "{phase} {:?}",
            fs::read_to_string(root.join("server.stderr"))
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(super) fn pause(w: &Workspace, task: &str, key: &str, main: &str) {
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["basis"]
        .clone();
    w.apply(key, main, json!({"operation":"question","thread":task,"basis":basis,"body":"Install now?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
}

pub(super) fn handoff_while_waiting(
    w: &mut Workspace,
    root: &Path,
    task: &str,
    report: &str,
    head: &str,
    prior: &str,
) {
    let log = root.join("server.stderr");
    let held = || {
        fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .any(|line| line.contains(head) && line.contains("decision clear=false"))
    };
    wait(root, "unanswered question", held);
    w.apply("handoff", "worker-a", json!({"operation":"bind","commission":"builtin-commission","generation":1,"session":"worker-a","reason":"Rotate main","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    w.stop();
    fs::remove_file(&log).unwrap();
    fs::write(root.join("queue-handoff"), "").unwrap();
    w.start();
    wait(root, "successor main", || {
        w.show()["main_brief"]["main_session"] == "worker-a"
    });
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let parked: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_checks WHERE report=?1
                AND json_extract(snapshot,'$.ready')=0)",
            [report],
            |row| row.get(0),
        )
        .unwrap();
    assert!(parked, "{}", fs::read_to_string(&log).unwrap_or_default());
    let fenced: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1)",
            [task],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!fenced, "{}", fs::read_to_string(&log).unwrap_or_default());
    let view = w.show();
    let comments: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == task && c["id"].as_str().unwrap().starts_with("landing-review-"))
        .collect();
    // Replaying the handoff cannot duplicate the receipt of either integration.
    assert_ne!(prior, head);
    assert_eq!(comments.len(), 2);
    for (comment, expected) in comments.iter().zip([prior, head]) {
        assert_eq!(comment["actor"], "worker-b");
        assert!(
            comment["body"].as_str().unwrap().contains(expected),
            "{comment}"
        );
    }
    assert!(!root.join("sent").exists());
    // A bad parked record must hold only its own report.
    assert_eq!(db.execute("UPDATE landing_checks SET snapshot=json_remove(snapshot,'$.head') WHERE report='ws-decision-a-report'", []).unwrap(),1);
    w.apply("clear-merge", "commander", json!({"operation":"withdraw_question","thread":task,"question":"pause-merge","reason":"Settled"}));
    // The damaged parked record is reported without stopping the next report.
    wait(root, "damaged parked record", || {
        fs::read_to_string(&log)
            .unwrap_or_default()
            .contains("Missing decision head")
    });
}

pub(super) fn twice(root: &Path, marker: &str) {
    wait(root, marker, || {
        fs::read_to_string(root.join(marker))
            .unwrap_or_default()
            .lines()
            .count()
            >= 2
    });
}

pub(super) fn web_trial(root: &Path, repo: &Path, merged: &str) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    let captures = repo.join(".git/ac-screens");
    let unsent = || {
        assert!(!repo.join(".git/ac-landing-pending").exists());
        assert!(!root.join("sent").exists());
    };
    wait(root, "wrong trial", || log().contains("differ from Verify"));
    unsent();
    assert!(!captures.exists() && !root.join("failed-builds").exists());
    run(
        repo,
        &["push", "origin", &format!("+{merged}:refs/pull/7/merge")],
    );
    twice(root, "failed-builds");
    unsent();
    let photos = root.join("photos");
    fs::create_dir(&photos).unwrap();
    for (size, w, h) in [("390x844-touch", 390, 844), ("1280x800", 1280, 800)] {
        let mut data = vec![];
        let mut encoder = png::Encoder::new(&mut data, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![0; (3 * w * h) as usize])
            .unwrap();
        for page in [
            "level0",
            "repository",
            "goal-board",
            "postit",
            "files",
            "links",
        ] {
            fs::write(photos.join(format!("{page}-{size}.png")), &data).unwrap();
        }
    }
    fs::copy(root.join("ci"), root.join("green")).unwrap();
    fs::write(root.join("paused"), r#"{"workflow_runs":[]}"#).unwrap();
    fs::write(root.join("pause-driver"), "").unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), root.join("screen-ac")).unwrap();
    twice(root, "failed-drivers");
    unsent();
    fs::remove_file(root.join("pause-driver")).unwrap();
    wait(root, "Verify changed during capture", || {
        log().contains("No Verify pull_request run")
    });
    unsent();
    assert_eq!(
        log().matches("Screen build failed at cargo build").count(),
        1
    );
    assert_eq!(
        log().matches("fixture browser unavailable").count(),
        0,
        "{}",
        log()
    );
    assert_eq!(log().matches("Screen browser failed").count(), 1);
    assert_eq!(fs::read_dir(&captures).unwrap().count(), 1);
    let slots: Value =
        serde_json::from_slice(&fs::read(root.join("builtin-slots/state.json")).unwrap()).unwrap();
    assert!(
        slots["slots"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["holder"].is_null())
    );
    fs::rename(root.join("green"), root.join("ci")).unwrap();
}
