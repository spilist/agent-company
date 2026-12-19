use super::{Workspace, run};
#[path = "silence.rs"]
mod silence;
use serde_json::{Value, json};
pub(super) use silence::{elapsed, judge_silence};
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

/// A conversation that is no task's own; the same request replays the same thread.
pub(super) fn elsewhere(w: &Workspace) -> String {
    let opened = w.apply("elsewhere", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}));
    opened["result"]["thread"].as_str().unwrap().to_owned()
}

/// Another conversation's question holds the task it affects, before merge and before install.
pub(super) fn pause(w: &Workspace, task: &str, key: &str, main: &str) {
    let thread = elsewhere(w);
    let basis = &crate::conversation::thread(w, &thread)["basis"];
    w.apply(key, main, json!({"operation":"question","thread":thread,"basis":basis,"body":"Install now?","options":[],"respondent":"commander","affects":[{"kind":"task","id":task}],"supersedes":null}));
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
    w.apply("clear-merge", "commander", json!({"operation":"withdraw_question","thread":elsewhere(w),"question":"pause-merge","reason":"Settled"}));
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

pub(super) fn web_trial(root: &Path, repo: &Path, merged: &str, head: &str, ci: impl FnOnce()) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    let captures = repo.join(".git/ac-screens");
    let held = [1, 2, 3, 4].map(|i| i.to_string().repeat(40));
    let unsent = || {
        assert!(!repo.join(".git/ac-landing-pending").exists());
        assert!(!root.join("sent").exists());
    };
    unsent();
    assert!(!captures.exists() && !root.join("failed-builds").exists());
    // Four comparisons are waiting for a decision. Their evidence holds no place, so the fifth
    // comparison below still starts.
    for name in &held {
        fs::create_dir_all(captures.join(name)).unwrap();
        fs::write(captures.join(name).join("screens.json"), name).unwrap();
    }
    run(
        repo,
        &["push", "origin", &format!("+{merged}:refs/pull/7/merge")],
    );
    ci();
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
    let absent = format!("No Verify pull_request run found for {head}");
    let changed = || log().matches(&absent).count();
    let before = changed();
    fs::remove_file(root.join("pause-driver")).unwrap();
    wait(root, "Verify changed during capture", || changed() > before);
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
    assert_eq!(fs::read_dir(&captures).unwrap().count(), 5);
    assert!(captures.join(merged).join("screens.json").is_file());
    for name in &held {
        assert_eq!(
            fs::read(captures.join(name).join("screens.json")).unwrap(),
            name.as_bytes()
        );
    }
    fs::rename(root.join("green"), root.join("ci")).unwrap();
}

pub(super) fn parked(
    w: &mut Workspace,
    root: &Path,
    count: usize,
    deliver: bool,
    task: &str,
    head: &str,
) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let parked = "SELECT count(*) FROM landing_checks WHERE json_extract(snapshot,'$.ready')=0";
    wait(root, "decision parked", || {
        db.query_row(parked, [], |row| row.get::<_, i64>(0))
            .unwrap()
            == count as i64
    });
    wait(root, "installation notice", || notified(w, task, head));
    if deliver {
        receive(w, root, &db, task, head);
    } else {
        // Exercise malformed time only after delivery has checked oldest-first ordering.
        expire(&db, count > 1);
    }
}

fn expire(db: &rusqlite::Connection, malformed: bool) {
    let claimed = "SELECT 1 FROM landing_checks WHERE json_extract(snapshot,'$.publishing')=1";
    assert!(!db.prepare(claimed).unwrap().exists([]).unwrap());
    db.execute("UPDATE workspace_comments SET recorded_at=CASE WHEN ?1 THEN 'now'
        ELSE strftime('%Y-%m-%dT%H:%M:%fZ','now','-90 seconds') END WHERE id GLOB 'install-needed-*'", [malformed]).unwrap();
}

fn receive(w: &mut Workspace, root: &Path, db: &rusqlite::Connection, task: &str, head: &str) {
    use super::super::{Overlord, pane};
    w.stop();
    let sql = "SELECT recorded_at FROM workspace_comments
               WHERE thread=?1 AND id GLOB 'install-needed-*'";
    let notice_time = || {
        db.query_row(sql, [task], |r| r.get::<_, String>(0))
            .unwrap()
    };
    let original = notice_time();
    // Only a committed queue scan removes stale progress.
    let marker =
        "INSERT INTO landing_progress(task,report,status) VALUES('obsolete','old','active')";
    db.execute(marker, []).unwrap();
    // Use the same parked report for the board and the next scheduled observation.
    assert_eq!(
        db.execute(
            "UPDATE workspace_schedules SET next_due_at=1 WHERE device='goal-premortem'",
            []
        )
        .unwrap(),
        1
    );
    // Earlier report and review notices have already been read by main.
    db.execute("INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment)
        SELECT 'worker-b',id,recorded_at,0 FROM workspace_comments WHERE id NOT GLOB 'install-needed-*'", []).unwrap();
    let main = || vec![pane("%1", "claude", "fixture-worker-b", "idle", json!({}))];
    let stand = Overlord::start(w, main());
    stand.draft("in progress");
    w.start();
    wait(root, "draft protected", || !stand.posts(409).is_empty());
    wait(root, "goal sample while parked", || {
        db.prepare("SELECT 1 FROM workspace_schedule_runs WHERE device='goal-premortem' AND due_at=1 AND finished_at IS NOT NULL").unwrap().exists([]).unwrap()
    });
    let view = w.show();
    let row = view["waiting"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["task"] == task)
        .unwrap();
    let sample = &view["schedules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["device"] == "goal-premortem")
        .unwrap()["premortem"];
    let report = &sample["goals"][row["mission"].as_str().unwrap()]["open"][task]["report"];
    let observed = &sample["reports"][report.as_str().unwrap()];
    assert_eq!(row["queued"], true);
    assert_eq!(observed["landing"]["head"], head);
    assert!(
        observed["next"]
            .as_str()
            .unwrap()
            .starts_with(row["standing"].as_str().unwrap()),
        "{observed} vs {row}, open {:?}",
        sample["goals"][row["mission"].as_str().unwrap()]["open"][task]
    );
    stand.set(vec![]);
    let first = &stand.posts(409)[0];
    assert_eq!(first["expect_idle"], true);
    assert!(
        first["text"]
            .as_str()
            .unwrap()
            .contains("Installation decision required for ws-decision-a-task"),
        "{first}"
    );
    assert!(stand.posts(200).is_empty());
    let pending = |w: &Workspace| {
        w.show()["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| {
                p["session"] == "worker-b"
                    && p["thread"].as_str().unwrap().starts_with("ws-decision-")
            })
            .count()
    };
    wait(root, "refusal undone", || pending(w) == 2);
    let stale = "SELECT 1 FROM landing_progress WHERE task='obsolete'";
    wait(root, "queue scan after restart", || {
        !db.prepare(stale).unwrap().exists([]).unwrap()
    });
    let basis = &crate::conversation::thread(w, task)["basis"];
    // The supervisor may scan between main asking and answering its own choice.
    w.apply("own-choice","worker-b",json!({"operation":"question","thread":task,"basis":basis,
        "body":"Install now?","grounds":"Observed both paths.","options":[format!("Install {head}"),"Hold"],"respondent":"worker-b","affects":[],"supersedes":null}));
    db.execute(marker, []).unwrap();
    wait(root, "scan with open main choice", || {
        !db.prepare(stale).unwrap().exists([]).unwrap()
    });
    assert_eq!(notice_time(), original);
    expire(db, false);
    w.apply("withdraw-own","worker-b",json!({"operation":"withdraw_question","thread":task,"question":"own-choice","reason":"Defer to commander"}));
    let repo = root.join("builtin-checkout");
    let origin = "refs/remotes/origin/main";
    let base = run(&repo, &["rev-parse", origin]);
    // An unrelated main, not a descendant: a moved base would instead let decision-a re-enter.
    let tree = run(&repo, &["rev-parse", &format!("{head}^{{tree}}")]);
    let unrelated = run(&repo, &["commit-tree", &tree, "-m", "unrelated"]);
    run(&repo, &["update-ref", origin, &unrelated]);
    assert_eq!(pending(w), 0, "a changed base retires both delayed notices");
    run(&repo, &["update-ref", origin, &base]);
    assert_eq!(pending(w), 2);
    let basis = &crate::conversation::thread(w, task)["basis"];
    let asked = w.apply("hold-second","worker-b",json!({"operation":"question","thread":task,"basis":basis,
        "body":"Install now?","options":[format!("Install {head}"),"Hold"],"respondent":"commander","affects":[],"supersedes":null}));
    assert_eq!(pending(w), 1);
    w.apply(
        "decline-second",
        "commander",
        json!({"operation":"answer","question":"hold-second","thread":task,
        "basis":asked["result"]["response_basis"],"body":"Hold"}),
    );
    w.stop();
    stand.draft("");
    stand.set(main());
    w.start();
    wait(root, "one main installation request", || {
        !stand.posts(200).is_empty()
    });
    let sent = &stand.posts(200)[0];
    assert_eq!(sent["expect_session_id"], "fixture-worker-b");
    assert!(
        sent["text"]
            .as_str()
            .unwrap()
            .contains("Installation decision required for ws-decision-a-task"),
        "{sent}"
    );
    stand.set(vec![pane(
        "%1",
        "claude",
        "fixture-worker-b",
        "idle",
        json!({"latest_request":sent["text"]}),
    )]);
    wait(root, "installation request settled", || pending(w) == 0);
    assert_eq!(
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"].as_str().unwrap().starts_with("install-needed-"))
            .count(),
        2
    );
    assert_eq!(
        stand
            .posts(200)
            .iter()
            .filter(|p| p["text"]
                .as_str()
                .unwrap()
                .contains("Installation decision required"))
            .count(),
        1
    );
    stand.set(vec![]);
}

pub(super) fn notified(w: &Workspace, task: &str, head: &str) -> bool {
    w.show()["comments"].as_array().unwrap().iter().any(|c| {
        c["thread"] == task
            && c["id"].as_str().unwrap().starts_with("install-needed-")
            && c["body"].as_str().unwrap().contains(head)
    })
}

pub(super) fn review(w: &Workspace, task: &str, head: &str, prior: Option<&Value>) -> Value {
    super::super::until("main decision notice for the head", || {
        w.show()["comments"].as_array()?.iter().find_map(|c| {
            let body = c["body"].as_str()?;
            if c["thread"] != task
                || !c["id"].as_str()?.starts_with("review-needed-")
                || !body.contains(head)
            {
                return None;
            }
            let evidence: Value =
                serde_json::from_str(body.split_once("docs/Landing.md for ")?.1).ok()?;
            (Some(&evidence) != prior).then_some(evidence)
        })
    })
}

pub(super) fn judge(w: &Workspace, task: &str, report: &str, key: &str, review: &Value) {
    w.apply(
        &format!("judge-{report}-{key}"),
        "worker-b",
        json!({"operation":"comment","landing_review":true,"thread":task,"report":report,
        "body":json!({"review":review,"verdict":"pass"}).to_string()}),
    );
}

pub(super) fn check_wait(view: &Value, task: &str, standing: &str, queued: bool) {
    let row = view["waiting"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["task"] == task)
        .unwrap();
    assert_eq!(row["session"], "commander");
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    assert_eq!(thread["status"]["needs_me"], !queued);
    assert_eq!(row["queued"] == true, queued);
    assert_eq!(row["standing"], standing);
    let goal = view["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == row["mission"])
        .unwrap();
    let turn = &goal["pulse"]["turns"][0];
    assert_eq!(turn["task"], task);
    assert_eq!(turn["who"], row["session"]);
    assert_eq!(turn["next"], if queued { "queue" } else { "assess" });
    if queued {
        assert_eq!(turn["step"], row["standing"]);
        let head = view["home"]["flow"]["queue"].as_str().unwrap();
        assert!(head.starts_with("Queue head ·"));
    }
}

pub(super) fn check_repair(w: &Workspace) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE landing_progress SET status='retry' WHERE task='ws-first-task'",
            []
        )
        .unwrap(),
        1
    );
    check_wait(&w.show(), "ws-first-task", "Awaiting judgement", false);
}

pub(super) fn green(save: impl Fn(&str, Value), sha: &str) {
    save(
        "original-jobs",
        json!({"total_count":1,"jobs":[{"name":"verify","run_id":8,"run_attempt":1,"head_sha":sha,"status":"completed","conclusion":"success"}]}),
    );
    let original = json!({"id":8,"run_attempt":1,"event":"push","name":"Verify","head_sha":sha,
                "head_branch":"main","status":"completed","conclusion":"success"});
    save("main", json!({"workflow_runs":[original]}));
    save("original", original);
}

pub(super) fn running(save: impl Fn(&str, Value), head: &str, pr: &Value, status: &str) {
    save(
        "ci",
        json!({"workflow_runs":[{"id":9,"event":"pull_request","name":"Verify","head_sha":head,
                "status":status,"conclusion":null,"pull_requests":[pr]}]}),
    );
}

pub(super) fn pending(root: &Path, head: &str) -> usize {
    fs::read_to_string(root.join("server.stderr"))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains(head) && line.contains("status in_progress"))
        .count()
}
