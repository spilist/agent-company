use super::*;
use super::delivery_relief::{delivered, receive, rotate_main, taken_by_b};

fn notice_to_main(w: &Workspace, stand: &Overlord, message: &str, details: &[&str]) {
    let from = Instant::now();
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    stand.post(200, 1);
    let took = from.elapsed();
    assert!(took < Duration::from_secs(20), "main waited {took:?}");
    delivered(w, stand, &[("worker-b", "request"), ("worker-c", message)]);
    let typed = receive(w, stand, 1, "fixture-c");
    let text = typed["text"].as_str().unwrap();
    assert!(text.len() < 20000, "notice is {} bytes", text.len());
    for detail in ["title:Deliver", "worker:worker-b"].iter().chain(details) {
        assert!(text.contains(*detail), "missing {detail} in {text}");
    }
}

#[test]
fn a_long_report_types_once_to_main_and_never_to_a_successor_or_a_new_main() {
    let (w, stand, thread, sortie) = taken_by_b();
    let long = |head: &str| format!("{head} {}", "x".repeat(70000));
    let report = json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"summary":long("Done once."),"commit":"a".repeat(40),"gate":{"status":"fail","observation":long("make verify failed at docs check")},"evidence":[{"reference":"fixture","observation":long("Checked.")}]});
    w.apply("report-b", "worker-b", report.clone());
    notice_to_main(&w, &stand, "report-b", &[
        &format!("Report task:{thread}"), "Done once.", "pass/blocker/unknown", "fixture:Checked.",
        "gate:fail", "make verify failed at docs check", "report:ws-report-b", "Reply on the page:",
    ]);
    let view = w.show();
    let body = |id: &str| {
        let comments = view["comments"].as_array().unwrap();
        comments.iter().find(|c| c["id"] == id).unwrap()["body"].as_str().unwrap()
    };
    assert!(body("report-b").len() <= 8192, "the notice body fits the excerpt cap");
    let kept = &view["journal"]["tasks"][0]["reports"][0];
    assert_eq!((&kept["summary"], &kept["evidence"]), (&report["summary"], &report["evidence"]));

    say(&w, "worker-b", &thread, "a-plan-record");
    w.apply("report-b", "worker-b", report);
    w.apply("amend-notice", "worker-b", json!({"operation":"amend","thread":thread,"comment":"report-b","body":"I changed my notice."}));
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-c", "report-b")]);

    register(&w, "d");
    let source = view["comments"][0]["source"].clone();
    w.apply("grant-d", "commander", json!({"operation":"grant","session":"worker-d","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Successor"}));
    let t = w.show()["threads"][0].clone();
    w.apply("assign-d", "worker-c", json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":"worker-d","reason":"Successor"}));
    stand.set(vec![pane("%1", "codex", "fixture-d", "idle", json!({}))]);
    let opening = receive(&w, &stand, 2, "fixture-d");
    assert!(opening["text"].as_str().unwrap().contains("From commander"));
    let instruction = "Report-task-reaches-the-worker";
    say(&w, "commander", &thread, instruction);
    let typed = receive(&w, &stand, 3, "fixture-d");
    let quoted = typed["text"].as_str().unwrap().lines().filter_map(|line| line.strip_prefix("> "));
    assert!(quoted.eq([instruction]), "{typed}");
    let routes = [("worker-b", "request"), ("worker-c", "report-b"), ("worker-d", "request"), ("worker-d", instruction)];
    delivered(&w, &stand, &routes);
    rotate_main(&w);
    delivered(&w, &stand, &routes);
}

const OWN: &str = "ws-own-task";
const TOLD: &str = "Report ws-own-report of task ws-own-task is installed, and you are its judge";

fn main_pane(state: &str, more: Value) -> Vec<Value> {
    vec![pane("%1", "claude", "fixture-worker-b", state, more)]
}

fn seen_by_main(stand: &Overlord, w: &Workspace, index: usize) -> String {
    let typed = stand.post(200, index);
    assert_eq!(typed["expect_session_id"], "fixture-worker-b");
    assert_eq!(typed["pane"], "%1");
    let id = typed["id"].as_str().unwrap();
    let seen_id = json!({"latest_request": format!("Agent Company delivery {id}")});
    stand.set(main_pane("idle", seen_id));
    until("main saw the text", || seen(w, index).then_some(()));
    typed["text"].as_str().unwrap().to_owned()
}

fn own_thread(w: &Workspace, viewer: &str) -> Value {
    let show = w.show_as(viewer);
    let threads = show["threads"].as_array().unwrap();
    threads.iter().find(|t| t["id"] == OWN).unwrap().clone()
}

fn assess_notices(w: &Workspace) -> usize {
    let show = w.show();
    let comments = show["comments"].as_array().unwrap();
    let assess = |c: &&Value| c["id"].as_str().unwrap().starts_with("assess-due-");
    comments.iter().filter(assess).count()
}

/// Record an installation while stopped, then start the real queue on a disposable checkout.
pub(crate) fn install(w: &mut Workspace, task: &str, report: &str) {
    w.stop();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    std::fs::create_dir(&repo).unwrap();
    let init = Command::new("git").args(["init", "-q"]).current_dir(&repo).status();
    assert!(init.unwrap().success());
    let repositories = json!({"ac":repo}).to_string();
    std::fs::write(root.join("repositories.json"), repositories).unwrap();
    std::fs::write(root.join("builtin-landing"), "").unwrap();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;").unwrap();
    db.execute("INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'done')", [task, report]).unwrap();
    w.start();
}

/// Main `worker-b` reads the report notice of `worker-a`'s queue report; `before` then runs, and
/// the queue installs the report.
fn queued(consumer: &str, before: impl Fn(&Workspace, &Overlord)) -> (Workspace, Overlord) {
    let mut w = Workspace::new();
    let stand = Overlord::start(&w, main_pane("idle", json!({})));
    w.stop();
    w.start();
    register(&w, "c");
    w.apply("own","commander",json!({"operation":"open","title":"Own","body":"Land and judge","requirements":"Land it","session":"worker-a","consumer":consumer}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("grant-a","commander",json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture worker"}));
    install_main(&w, "worker-b", "main-b", "bind-b");
    let take = json!({"operation":"take","task":OWN,"expected":w.basis_for(OWN)});
    w.apply("own-take", "worker-a", take);
    w.apply("own-report","worker-a",json!({"operation":"report","task":OWN,"expected":w.basis_for(OWN),"sortie":"ws-own-take","summary":"Done","commit":"1".repeat(40),"gate":{"status":"pass","observation":"Verified"},"evidence":[{"reference":"ac:queue","observation":"routine"}]}));
    assert!(seen_by_main(&stand, &w, 0).contains(&format!("Report task:{OWN}")));
    before(&w, &stand);
    install(&mut w, OWN, "ws-own-report");
    queue_pass(&w);
    (w, stand)
}

// The first queue transaction creates the table. After restart that same
// transaction purges stale checks for completed reports, after deciding notices.
fn queue_pass(w: &Workspace) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until("a queue pass", || {
        let ready: bool = db.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM landing_checks WHERE report='ws-own-report')",
            [], |row| row.get(0)
        ).ok()?;
        ready.then_some(())
    });
}

fn main_turns(w: &Workspace, stand: &Overlord, total: usize) {
    let view = w.show();
    let d = &view["delivery"];
    assert!(d["pending"].as_array().unwrap().iter().all(|p| p["session"] != "worker-b"));
    let attempts: Vec<_> = d["attempts"].as_array().unwrap().iter().map(|a| a["id"].clone()).collect();
    let posts: Vec<_> = stand.posts(200).iter().map(|p| p["id"].clone()).collect();
    assert_eq!((attempts.len(), &attempts), (total, &posts));
}

/// The seat of a former main follows the role, so the queue tells the current main of its turn.
#[test]
fn an_installed_queue_report_named_to_a_former_main_reaches_the_current_main_once_after_its_wait() {
    let review = |w: &Workspace, key: &str| {
        w.apply(key,"worker-b",json!({"operation":"comment","thread":OWN,"landing_review":true,"report":"ws-own-report","body":"Reviewed."}));
    };
    let (mut w, stand) = queued("worker-c", |w, stand| {
        for (session, old) in [("worker-c", "main-b"), ("worker-b", "main-worker-c")] {
            w.apply(&format!("end-{old}"),"commander",json!({"operation":"revoke_commission","commission":old,"reason":"Rotate main"}));
            install_main(w, session, &format!("main-{session}"), &format!("bind-{session}"));
        }
        review(w, "before");
        // A question on the report is a recorded wait: the notice waits with it.
        let basis = own_thread(w, "commander")["basis"].clone();
        w.apply("hold","worker-b",json!({"operation":"question","thread":OWN,"basis":basis,"body":"Hold the judgement?","options":["Yes","No"],"respondent":"commander","affects":[],"supersedes":null}));
        stand.set(main_pane("working", json!({})));
    });
    until("the notice recorded", || (assess_notices(&w) == 1).then_some(()));
    main_turns(&w, &stand, 1);
    let others = ["Automatic install failed", "Automatic install is held"];
    for (kind, text) in ["failed", "held"].iter().zip(others) {
        sql(&w, &format!("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
            SELECT 'install-{kind}-1',thread,actor,'{text}',recorded_at,source,digest FROM workspace_comments WHERE id GLOB 'assess-due-*'"));
    }
    review(&w, "after");
    let basis = own_thread(&w, "commander")["basis"].clone();
    w.apply("settle","commander",json!({"operation":"answer","thread":OWN,"question":"hold","basis":basis,"body":"No"}));
    stand.set(main_pane("idle", json!({})));
    let text = seen_by_main(&stand, &w, 1);
    for kept in [TOLD, others[0], others[1]] {
        assert!(text.contains(kept), "{kept} missing from {text}");
    }
    // The notice's row is never queued; only this Board reading checks that the queue reads `done` alike.
    let state = &own_thread(&w, "worker-b")["status"]["state"];
    assert_eq!(state, "your_assessment", "the Board reads the same turn");
    // Neither queue passes nor a restart repeat the same turn.
    w.stop();
    sql(&w, "INSERT INTO landing_checks VALUES('ws-own-report','{}')");
    w.start();
    queue_pass(&w);
    main_turns(&w, &stand, 2);
    assert_eq!(assess_notices(&w), 1);
}

#[test]
fn an_installed_queue_report_judged_by_another_tells_main_nothing() {
    let (w, stand) = queued("commander", |_, _| {});
    main_turns(&w, &stand, 1);
    assert_eq!(assess_notices(&w), 0);
}

#[test]
fn only_the_delivered_wait_gets_the_reminder_when_the_answer_follows_separately() {
    let (w, stand, thread, sortie) = taken_by_b();
    stand.set(vec![]);
    w.apply("held", "worker-b", json!({"operation":"wait","task":thread,"expected":w.basis(),
        "sortie":sortie,"reason":"w".repeat(4000),"resume_when":"Evidence arrives","uncertain":false}));
    let question = w.apply("which", "worker-c", json!({"operation":"question","thread":thread,
        "basis":w.show()["threads"][0]["basis"],"body":"Which boundary?","options":[],
        "respondent":"worker-b","affects":[],"supersedes":null}));
    w.apply("answered", "worker-b", json!({"operation":"answer","thread":thread,"question":"which",
        "basis":question["result"]["response_basis"],"body":"a".repeat(9000)}));
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let wait = receive(&w, &stand, 1, "fixture-c");
    let answer = receive(&w, &stand, 2, "fixture-c");
    let first = wait["text"].as_str().unwrap();
    let next = answer["text"].as_str().unwrap();
    assert!(first.contains("message held") && first.contains("skip confirmation"));
    assert!(next.contains("message answered") && next.contains("Reply on the page:"));
    assert!(!next.contains("skip confirmation"));
}

#[test]
fn waits_survive_main_rotation_and_follow_the_current_report() {
    let (mut w, stand, thread, sortie) = taken_by_b();
    let read = |w: &Workspace| crate::success(Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "waits", &w.endpoint])
        .arg(w.credential("worker-e"))
        .output().unwrap());
    w.apply("first-wait", "worker-b", json!({"operation":"wait","task":thread,"expected":w.basis(),
        "sortie":sortie,"reason":"Need decision","resume_when":"Decision recorded","uncertain":false}));
    notice_to_main(&w, &stand, "first-wait", &[
        &format!("Waiting task:{thread}"), "Need decision", "resume_when:Decision recorded",
        "uncertain:false", "commit:none", "A reply can wake the worker", "skip confirmation",
    ]);
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-c", "first-wait")]);
    rotate_main(&w);
    w.stop();
    w.start();
    let task = &w.show_as("worker-e")["journal"]["tasks"][0];
    assert_eq!(read(&w), json!([{"task":thread,"title":task["revisions"][0]["title"],"report":task["reports"][0]}]));
    assert_eq!(task["reports"][0]["outcome"], "waiting");
    assert_eq!(task["reports"][0]["resume_when"], "Decision recorded");
    w.apply("next-wait", "worker-b", json!({"operation":"wait","task":thread,"expected":w.basis(),
        "sortie":sortie,"reason":"Receipt unknown","resume_when":"Receipt found","uncertain":true}));
    let current = read(&w);
    assert_eq!(current[0]["report"], w.show()["journal"]["tasks"][0]["reports"][1]);
    assert_eq!(current[0]["report"]["summary"], "Receipt unknown");
    assert_eq!(current.as_array().unwrap().len(), 1);
    w.apply("finished", "worker-b", json!({"operation":"report","task":thread,"expected":w.basis(),
        "sortie":sortie,"summary":"Receipt found","evidence":[{"reference":"fixture","observation":"Recorded"}]}));
    assert_eq!(read(&w), json!([]));
}
