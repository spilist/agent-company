use super::{Workspace, git, workspace};
#[path = "serial_queue/arrival.rs"]
mod arrival;
use serde_json::{Value, json};
use std::fs;
#[path = "serial_queue/entry.rs"]
mod entry;
#[path = "serial_queue/helpers.rs"]
mod helpers;
#[path = "serial_queue/install_failure.rs"]
mod install_failure;
#[path = "serial_queue/lanes.rs"]
mod lanes;
#[path = "serial_queue/queue.rs"]
mod queue;
#[path = "serial_queue/retired.rs"]
mod retired;
#[path = "serial_queue/review_wait.rs"]
mod review_wait;
#[path = "serial_queue/screen.rs"]
pub(crate) mod screen;
#[path = "serial_queue/stand_in.rs"]
mod stand_in;
use helpers::{pause, twice, wait};
use queue::{Lane, Queue};

#[test]
fn automatic_queue_reviews_only_the_integration_and_waits_through_install() {
    let (mut q, reports) = Queue::single(
        &[
            "manual",
            "decision-a",
            "decision-b",
            "first",
            "second+web/second",
            "third",
        ],
        "none",
    );
    let root = q.root.clone();
    let repo = q.repo.clone();
    let git = |args: &[&str]| git(&repo, args);
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    let revision = q.w.store.join("runtime/current/revision");
    let hold = repo.join(".git/ac-landing-pending");
    let branches = || {
        git(&["ls-remote", "--heads", "origin", "ac-report-*"])
            .lines()
            .count()
    };
    // The second integration cannot capture its screen. The third can land while it yields.
    let mut failed_screen_head = None;
    for (turn, position) in [0usize, 1, 2, 3, 4, 0, 3].into_iter().enumerate() {
        let name = ["decision-a", "decision-b", "first", "second", "third"][position];
        let lane = q.integration(name, &reports[position], 7);
        let head = lane.head.as_str();
        let task: &str = &lane.task();
        let current: &str = &lane.report();
        assert_eq!((q.posts().len(), branches()), (turn + 1, turn + 1));
        assert!(q.holders() <= 1, "one publication lane");
        q.green(&q.base);
        if matches!(turn, 1 | 2) {
            q.w.apply(&format!("undetermined-{turn}"),"worker-b",json!({"operation":"comment","landing_review":true,"thread":task,"report":current,
                "body":json!({"review":{"reference":"pending","observation":"Awaiting exact discussion"},"verdict":"unknown"}).to_string()}));
        }
        let comments = json!([lane.ready()]);
        if turn == 2 {
            // An earlier review names another head: the receipt waits until the new one arrives.
            let zero = "0".repeat(40);
            q.expose(
                &lane,
                &json!([{"id":12,"user":{"login":"spilist"},
                "body":format!("Independent review · Ready\nReviewed head: {zero}\nBase: {zero}\n\nNo blockers.")}]),
            );
        } else if turn == 4 {
            for channel in ["reviews", "inline"] {
                q.save(channel, &json!([]));
            }
            q.expose(&lane, &json!([]));
        } else {
            q.expose(&lane, &comments);
        }
        let clock = (turn == 4)
            .then(|| helpers::elapsed(&repo, task, current, &reports[position], head, &q.base));
        let pending = || helpers::pending(&root, head);
        let check_lane = || {
            assert_eq!(q.publishing(), [current], "{}", log());
            assert_eq!(branches(), turn + 1);
        };
        let mut prior = None;
        if matches!(turn, 0 | 2) {
            if turn == 0 {
                // Verify keeps the lane even after main approves the current discussion.
                q.ci(&lane, "queued", Value::Null);
                let early = helpers::review(&q.w, task, head, None);
                helpers::judge(&q.w, task, current, "early", &early);
                prior = Some(early);
            }
            let before = pending();
            q.ci(&lane, "in_progress", Value::Null);
            q.wait("CI in flight", || pending() > before);
            check_lane();
            assert!(!helpers::notified(&q.w, task, head), "still waiting for CI");
            helpers::check_wait(&q.w.show(), task, "Check publication", true);
        }
        if turn == 0 {
            q.reply(&lane, "Follow-up evidence");
        }
        if turn == 2 {
            // Fail each read once with Verify still active, in pass order. Only the lane holder
            // runs and a failed pass reads nothing more, so each next failure proves the holder
            // resumed: a new holder would stop at its own lookup. Verify then succeeds at once: the
            // review wait below needs that holder past the Verify read, and checks the lane there.
            for prefix in [
                "pulls?",
                "pulls/7",
                "actions/workflows/verify.yml/runs?event=pull_request",
            ] {
                fs::write(root.join("staging"), prefix).unwrap();
                fs::rename(root.join("staging"), root.join("fail-read")).unwrap();
                q.wait("failed GitHub read", || root.join("read-failed").exists());
                fs::remove_file(root.join("read-failed")).unwrap();
            }
        }
        // The supervisor prints a hold only when it changes; pending CI never shows this one.
        let missing = || log().matches("No complete Independent review").count();
        let reviewed = missing();
        let (merged, _) = q.merge_of(&lane);
        // One wrong snapshot, then a fresh verified merge on the replacement base.
        if turn == 6 {
            pause(&q.w, task, "pause-merge", "worker-b");
            screen::photos_and_link(&root);
        }
        if matches!(turn, 3 | 6) {
            let shown = if turn == 3 { head } else { &merged };
            git(&["push", "origin", &format!("+{shown}:refs/pull/7/merge")]);
        }
        q.verify(&lane);
        if turn == 2 {
            // The next external review has not arrived. The lane must stay with this report;
            // releasing it here would publish a second integration on the same base.
            q.wait("review pending", || missing() > reviewed);
            check_lane();
            q.save("comments", &comments);
        }
        q.confirm(&lane);
        if turn == 3 {
            failed_screen_head = Some(lane.head.clone());
            q.wait("screen failure yields", || {
                log().contains("differ from Verify")
            });
            q.untouched();
            continue;
        }
        let review = helpers::review(&q.w, task, head, prior.as_ref());
        if turn <= 2 {
            check_lane();
            q.untouched();
        }
        assert!(!helpers::notified(&q.w, task, head), "undecided");
        if clock.is_some() {
            helpers::judge_silence(&q.w, task, current, &review);
        } else {
            helpers::judge(&q.w, task, current, head, &review);
        }
        if position < 2 {
            // Turn 5 parks decision-a again on the new base; decision-b's hold keeps it unpublished.
            helpers::parked(&mut q.w, &root, turn.min(1) + 1, turn == 1, task, head);
            q.untouched();
            continue;
        }
        if turn == 6 {
            let failed = failed_screen_head.as_deref().unwrap();
            helpers::handoff_while_waiting(&mut q.w, &root, task, current, head, failed);
        }
        q.wait("merge", || q.sent().is_some());
        git(&["push", "origin", &format!("{merged}:refs/heads/main")]);
        if turn == 6 {
            let held: Value = serde_json::from_slice(&fs::read(&hold).unwrap()).unwrap();
            assert_eq!(held["screens"]["merge"], merged);
            assert_eq!(held["screens"]["outcome"], "no visible change");
            q.reply(&lane, "Follow-up evidence");
        }
        q.wait("old push held", || {
            log().contains(&format!("No matching Verify push run for {merged}"))
        });
        assert!(hold.exists());
        assert_ne!(fs::read_to_string(&revision).ok(), Some(merged.clone()));
        assert!(q.holders() <= 1, "one publication lane");
        assert_eq!(q.sent().unwrap(), head);
        if clock.is_some() {
            q.save("inline", &json!([{"id":42}]));
        }
        if turn == 2 {
            install_failure::arm(&q.w);
        }
        q.green(&merged);
        if turn == 2 {
            install_failure::recover(&q.w, &root, task, &merged);
        }
        if let Some(path) = clock {
            twice(&root, "inline-reads");
            assert!(!path.exists());
            assert!(!q.w.store.join("landing-install.json").exists());
            let prior = serde_json::from_slice::<Value>(&fs::read(&hold).unwrap()).unwrap();
            q.save("comments", &comments);
            let late = helpers::review(&q.w, task, head, Some(&prior["review"]));
            assert!(
                late["reference"]
                    .as_str()
                    .unwrap()
                    .contains("issuecomment-12")
            );
            assert!(!q.w.store.join("landing-install.json").exists());
            helpers::judge(&q.w, task, current, "late", &late);
        }
        if turn == 6 {
            let reason = "Installation decision no longer clear";
            let original = fs::read(&hold).unwrap();
            let prior = &serde_json::from_slice::<Value>(&original).unwrap()["review"];
            let evidence = helpers::review(&q.w, task, head, Some(prior));
            assert!(!q.w.store.join("landing-install.json").exists());
            assert_eq!(fs::read(&hold).unwrap(), original);
            let decide = |key: &str, verdict: &str| {
                q.w.apply(
                    key,
                    "worker-a",
                    json!({"operation":"comment","landing_review":true,"thread":task,"report":current,
                    "body":json!({"review":evidence,"verdict":verdict}).to_string()}),
                );
            };
            pause(&q.w, task, "pause-install", "worker-a");
            decide("pass-reply", "pass");
            wait(&root, "late question", || log().contains(reason));
            fs::write(root.join("count-polls"), "").unwrap();
            twice(&root, "polls");
            assert!(!q.w.store.join("landing-install.json").exists() && hold.exists());
            decide("late-block", "blocker");
            q.w.apply("clear-install", "commander", json!({"operation":"withdraw_question","thread":helpers::elsewhere(&q.w),"question":"pause-install","reason":"Settled"}));
            fs::write(root.join("polls"), "").unwrap();
            twice(&root, "polls");
            assert!(!root.join("launches").exists());
            wait(&root, "late main blocker", || {
                log().contains("Installation review held")
            });
            assert!(!q.w.store.join("landing-install.json").exists() && hold.exists());
            let activating = root.join("unit-status.fixture");
            fs::write(&activating, "unit-activating").unwrap();
            decide("resolve-block", "pass");
            assert_eq!(log().matches(reason).count(), 1);
            wait(&root, "installation reserved", || {
                q.w.store.join("landing-install.json").exists()
                    && fs::read_to_string(&revision).ok() == Some(merged.clone())
            });
            q.w.stop();
            let db = rusqlite::Connection::open(q.w.store.join("journal.sqlite3")).unwrap();
            // An unrelated superseded report must not prevent the owner from completing.
            db.execute("INSERT INTO landing_progress(task,report,status) VALUES('superseded','old','active')", []).unwrap();
            assert!(hold.exists() && q.w.store.join("landing-install.json").exists());
            retired::offer(&root, &repo);
            q.reply(&lane, "After launch");
            fs::remove_file(activating).unwrap();
            q.w.start();
            wait(&root, "installed receipt", || !hold.exists());
            let saved: String = db
                .query_row(
                    "SELECT review_receipt FROM landing_progress WHERE task=?1 AND status='done'",
                    [task],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(saved, evidence.to_string());
        }
        q.wait("installation", || !hold.exists());
        assert_eq!(q.sent().unwrap(), head);
        assert_eq!(q.lines("launches"), [merged.as_str()]);
        q.base = merged;
        q.installed();
    }
    for file in ["first", "web/second", "third"] {
        assert!(repo.join(file).exists());
    }
    assert!(!repo.join("manual").exists());
    retired::check(&root);
    let view = q.w.show();
    helpers::check_wait(&view, "ws-first-task", "Awaiting judgement", false);
    helpers::check_repair(&q.w);
    let comments = view["comments"].as_array().unwrap();
    assert!(
        !comments
            .iter()
            .any(|c| c["id"].as_str().unwrap().starts_with("repair-"))
    );
}
