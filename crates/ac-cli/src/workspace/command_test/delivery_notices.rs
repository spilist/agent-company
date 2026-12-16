use super::*;
use super::delivery_relief::{key, rotate_main, taken_by_b};

fn notice_to_main(stand: &Overlord, details: &[&str]) -> Value {
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    let typed = stand.post(200, 1);
    let text = typed["text"].as_str().unwrap();
    assert!(text.len() < 20000, "notice is {} bytes", text.len());
    for detail in ["title:Deliver", "worker:worker-b"].iter().chain(details) {
        assert!(text.contains(*detail), "missing {detail} in {text}");
    }
    typed
}

#[test]
fn a_worker_report_types_once_to_the_current_main() {
    let (w, stand, thread, sortie) = taken_by_b();
    let report = json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"summary":"Fixture done.","commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Checked."}]});
    w.apply("report-b", "worker-b", report.clone());
    notice_to_main(&stand, &[
        &format!("Report task:{thread}"), "Fixture done.", "pass/blocker/unknown",
        "fixture:Checked.", "gate:not_run", "report:ws-report-b",
    ]);
    // Plan comments still never type to main.
    w.apply(
        "plan-b",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"a plan record"}),
    );
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        2,
        "progress after report does not type again"
    );
    assert_eq!(
        w.show()["delivery"]["pending"],
        json!([]),
        "no pending after delivery"
    );
    // Double-apply is idempotent: notice is one row.
    w.apply("report-b", "worker-b", report);
    let notices: i64 = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap().query_row("SELECT COUNT(*) FROM workspace_comments WHERE thread=?1 AND json_extract(source,'$.kind')='report_notice'", [&thread], |r| r.get(0)).unwrap();
    assert_eq!(notices, 1, "one report notice row after double-apply");
}
#[test]
fn a_worker_wait_types_once_to_the_current_main() {
    let (w, stand, thread, sortie) = taken_by_b();
    w.apply(
        "wait-b",
        "worker-b",
        json!({"operation":"wait","task":thread,"expected":w.basis(),"sortie":sortie,"reason":"Blocked on decision","resume_when":"main decides","uncertain":false}),
    );
    notice_to_main(&stand, &[
        &format!("Waiting task:{thread}"), "Blocked on decision", "resume_when:main decides",
        "uncertain:false", "commit:none",
    ]);
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 2, "one wait notice only");
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
}
#[test]
fn a_report_notice_is_not_retyped_to_a_new_main_and_never_to_the_reporter_or_successor() {
    let (w, stand, thread, sortie) = taken_by_b();
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"summary":"Done once.","gate":{"status":"fail","observation":"make verify failed at docs check"},"evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    let first_main = notice_to_main(&stand, &["Done once.", "gate:fail", "make verify failed at docs check"]);
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-c",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", first_main["id"].as_str().unwrap())}),
    )]);
    until("the main text seen", || seen(&w, 1).then_some(()));
    // Successor to the same thread does not get the notice.
    let t = w.show()["threads"][0].clone();
    w.apply(
        "register-d",
        "commander",
        json!({"operation":"register","session":"worker-d","engine":"codex","provider_session":"fixture-d","label":"worker-d"}),
    );
    key(&w, "worker-d");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("grant-d", "commander", json!({"operation":"grant","session":"worker-d","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Successor"}));
    w.apply("assign-d", "worker-c", json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":"worker-d","reason":"Successor"}));
    // Successor gets the commander's opening, not the notice.
    stand.set(vec![pane("%1", "codex", "fixture-d", "idle", json!({}))]);
    let succ_first = stand.post(200, 2);
    let succ_text = succ_first["text"].as_str().unwrap().to_owned();
    assert!(
        !succ_text.contains("Report task:"),
        "successor does not get the report notice"
    );
    assert!(
        succ_text.contains("From commander"),
        "successor gets the commander opening"
    );
    stand.set(vec![pane(
        "%1",
        "codex",
        "fixture-d",
        "idle",
        json!({"latest_request": format!("Agent Company delivery {}", succ_first["id"].as_str().unwrap())}),
    )]);
    until("the successor text seen", || seen(&w, 2).then_some(()));
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        3,
        "successor and reporter do not get the notice, successor gets opening"
    );
    // A new main must not retype an already delivered notice.
    rotate_main(&w, || {});
    // Inspect selection before the new pane can consume a stray notice.
    assert_eq!(w.show()["delivery"]["pending"], json!([]), "already acknowledged before handoff");
    stand.set(vec![pane("%1", "codex", "fixture-e", "idle", json!({}))]);
    stand.rounds();
    assert_eq!(
        stand.posts(200).len(),
        3,
        "new main does not retype an already delivered notice"
    );
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
}
#[test]
fn a_long_valid_report_still_types_once_to_main_with_excerpt_and_report_id() {
    let (w, stand, thread, sortie) = taken_by_b();
    let summary = format!("LONGHEAD {}", "x".repeat(70000));
    let observation = "y".repeat(70000);
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"gate":{"status":"pass","observation":observation},"summary":summary,"evidence":[{"reference":"fixture","observation":"z".repeat(70000)}]}),
    );
    notice_to_main(&stand, &[
        &format!("Report task:{thread}"), "report:ws-report-b", "LONGHEAD", "gate:pass",
    ]);
    let body: String = rusqlite::Connection::open(w.store.join("journal.sqlite3"))
        .unwrap()
        .query_row(
            "SELECT body FROM workspace_comments WHERE thread=?1 AND json_extract(source,'$.kind')='report_notice'",
            [&thread],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        body.len() <= 8192,
        "the notice body fits the excerpt cap: {} bytes",
        body.len()
    );
    let reports = w.show()["journal"]["tasks"][0]["reports"].clone();
    assert_eq!(
        reports[0]["summary"], summary,
        "the full summary stays on the report"
    );
    assert_eq!(
        reports[0]["evidence"][0]["observation"],
        "z".repeat(70000),
        "the full evidence stays on the report"
    );
    assert_eq!(stand.posts(200).len(), 2, "one text to main only");
    assert_eq!(w.show()["delivery"]["pending"], json!([]));
}

const OWN: &str = "ws-own-task";
const TOLD: &str = "Report ws-own-report of task ws-own-task is installed, and you are its judge";

fn main_pane(state: &str, more: Value) -> Vec<Value> {
    vec![pane("%1", "claude", "fixture-worker-b", state, more)]
}

fn seen_by_main(stand: &Overlord, w: &Workspace, index: usize) -> String {
    let typed = stand.post(200, index);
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

fn told(stand: &Overlord) -> usize {
    let posts = stand.posts(200);
    posts.iter().filter(|p| p["text"].as_str().unwrap().contains(TOLD)).count()
}

fn assess_notices(w: &Workspace) -> usize {
    let show = w.show();
    let comments = show["comments"].as_array().unwrap();
    let assess = |c: &&Value| c["id"].as_str().unwrap().starts_with("assess-due-");
    comments.iter().filter(assess).count()
}

/// Main `worker-b` reads the report notice of `worker-a`'s queue report; `before` then runs, and
/// the queue installs the report.
fn queued(consumer: &str, before: impl Fn(&Workspace, &Overlord)) -> (Workspace, Overlord) {
    let mut w = Workspace::new();
    let stand = Overlord::start(&w, main_pane("idle", json!({})));
    w.stop();
    w.start();
    w.apply("own","commander",json!({"operation":"open","title":"Own","body":"Land and judge","requirements":"Land it","session":"worker-a","consumer":consumer}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("grant-a","commander",json!({"operation":"grant","session":"worker-a","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture worker"}));
    w.apply("main-duty","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage","work","assess"],"source":source,"reason":"Fixture main"}));
    w.apply("main-bind","worker-b",json!({"operation":"bind","commission":"main-duty","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Main is registered."}]}));
    let take = json!({"operation":"take","task":OWN,"expected":w.basis_for(OWN)});
    w.apply("own-take", "worker-a", take);
    w.apply("own-report","worker-a",json!({"operation":"report","task":OWN,"expected":w.basis_for(OWN),"sortie":"ws-own-take","summary":"Done","commit":"1".repeat(40),"gate":{"status":"pass","observation":"Verified"},"evidence":[{"reference":"ac:queue","observation":"routine"}]}));
    assert!(seen_by_main(&stand, &w, 0).contains(&format!("Report task:{OWN}")));
    before(&w, &stand);
    // The queue records the installation; the server then runs the ac queue on its checkout.
    w.stop();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    std::fs::create_dir(&repo).unwrap();
    let init = Command::new("git").args(["init", "-q"]).current_dir(&repo).status();
    assert!(init.unwrap().success());
    let repositories = json!({"ac":repo}).to_string();
    std::fs::write(root.join("repositories.json"), repositories).unwrap();
    for file in ["serial-queue", "builtin-landing"] {
        std::fs::write(root.join(file), "").unwrap();
    }
    sql(&w, "CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;
        INSERT INTO landing_progress(task,report,status) VALUES('ws-own-task','ws-own-report','done');");
    w.start();
    until("a queue pass", || {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).ok()?;
        db.table_exists(None, "landing_checks").ok()?.then_some(())
    });
    (w, stand)
}

#[test]
fn an_installed_queue_report_reaches_its_judging_main_once_after_its_wait() {
    // A question on the report is a recorded wait: the notice waits with it.
    let (mut w, stand) = queued("worker-b", |w, _| {
        let basis = own_thread(w, "commander")["basis"].clone();
        w.apply("hold","worker-b",json!({"operation":"question","thread":OWN,"basis":basis,"body":"Hold the judgement?","options":["Yes","No"],"respondent":"commander","affects":[],"supersedes":null}));
    });
    until("the notice recorded", || (assess_notices(&w) == 1).then_some(()));
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1, "held by the question");
    let basis = own_thread(&w, "commander")["basis"].clone();
    w.apply("settle","commander",json!({"operation":"answer","thread":OWN,"question":"hold","basis":basis,"body":"No"}));
    until("main told of its turn", || {
        let posts = stand.posts(200);
        let index = posts.iter().position(|p| p["text"].as_str().unwrap().contains(TOLD))?;
        seen_by_main(&stand, &w, index);
        Some(())
    });
    let state = &own_thread(&w, "worker-b")["status"]["state"];
    assert_eq!(state, "your_assessment", "the Board reads the same turn");
    // Neither queue passes nor a restart repeat the same turn.
    w.stop();
    w.start();
    stand.rounds();
    stand.rounds();
    assert_eq!(told(&stand), 1);
    assert_eq!(assess_notices(&w), 1);
}

#[test]
fn an_installed_queue_report_judged_by_another_tells_main_nothing() {
    let (w, stand) = queued("commander", |_, _| {});
    stand.rounds();
    stand.rounds();
    assert_eq!(stand.posts(200).len(), 1);
    assert_eq!(assess_notices(&w), 0);
}

#[test]
fn an_installed_report_main_assessed_before_delivery_is_not_typed() {
    // Main is busy when the queue installs, and assesses before its pane is free.
    let (w, stand) = queued("worker-b", |_, stand| stand.set(main_pane("working", json!({}))));
    until("the notice recorded", || (assess_notices(&w) == 1).then_some(()));
    w.apply("judged","worker-b",json!({"operation":"assess","task":OWN,"expected":w.basis_for(OWN),"report":"ws-own-report","verdict":"accept","summary":"Checked the installed result.","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}));
    stand.set(main_pane("idle", json!({})));
    stand.rounds();
    stand.rounds();
    assert_eq!(told(&stand), 0);
}
