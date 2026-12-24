use super::*;
use super::delivery_relief::{delivered, instruction, key, receive, rotate_main, taken_by_b};

fn notice_to_main(w: &Workspace, stand: &Overlord, message: &str, details: &[&str]) {
    stand.set(vec![pane("%1", "codex", "fixture-c", "idle", json!({}))]);
    stand.post(200, 1);
    delivered(w, stand, &[("worker-b", "request"), ("worker-c", message)]);
    let typed = receive(w, stand, 1, "fixture-c");
    let text = typed["text"].as_str().unwrap();
    assert!(text.len() < 20000, "notice is {} bytes", text.len());
    for detail in ["title:Deliver", "worker:worker-b"].iter().chain(details) {
        assert!(text.contains(*detail), "missing {detail} in {text}");
    }
}

#[test]
fn a_worker_report_types_once_to_the_current_main() {
    let (w, stand, thread, sortie) = taken_by_b();
    let report = json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"summary":"Fixture done.","commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Checked."}]});
    w.apply("report-b", "worker-b", report.clone());
    notice_to_main(&w, &stand, "report-b", &[
        &format!("Report task:{thread}"), "Fixture done.", "pass/blocker/unknown",
        "fixture:Checked.", "gate:not_run", "report:ws-report-b",
    ]);
    // Plan comments still never type to main.
    w.apply(
        "plan-b",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"a plan record"}),
    );
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-c", "report-b")]);
    // Double-apply is idempotent: notice is one row.
    w.apply("report-b", "worker-b", report);
    let notices: i64 = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap().query_row("SELECT COUNT(*) FROM workspace_comments WHERE thread=?1 AND json_extract(source,'$.kind')='report_notice'", [&thread], |r| r.get(0)).unwrap();
    assert_eq!(notices, 1, "one report notice row after double-apply");
    // Keep progress out of the next commander message on the worker route too.
    stand.set(vec![pane("%1", "codex", "fixture-b", "idle", json!({}))]);
    instruction(&w, &stand, &thread, 2, "fixture-b", "Report task: commander still reaches the worker");
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-c", "report-b"), ("worker-b", "instruction")]);
    assert!(w.show()["comments"].as_array().unwrap().iter().any(|c| c["id"] == "instruction"));
}
#[test]
fn a_report_notice_is_not_retyped_to_a_new_main_and_never_to_the_reporter_or_successor() {
    let (w, stand, thread, sortie) = taken_by_b();
    w.apply(
        "report-b",
        "worker-b",
        json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"summary":"Done once.","gate":{"status":"fail","observation":"make verify failed at docs check"},"evidence":[{"reference":"fixture","observation":"Checked."}]}),
    );
    notice_to_main(&w, &stand, "report-b", &["Done once.", "gate:fail", "make verify failed at docs check"]);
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
    let succ_first = receive(&w, &stand, 2, "fixture-d");
    let succ_text = succ_first["text"].as_str().unwrap().to_owned();
    assert!(
        !succ_text.contains("Report task:"),
        "successor does not get the report notice"
    );
    assert!(
        succ_text.contains("From commander"),
        "successor gets the commander opening"
    );
    let routes = [("worker-b", "request"), ("worker-c", "report-b"), ("worker-d", "request")];
    delivered(&w, &stand, &routes);
    // A new main must not retype an already delivered notice.
    rotate_main(&w, || {});
    delivered(&w, &stand, &routes);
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
    notice_to_main(&w, &stand, "report-b", &[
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
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-c", "report-b")]);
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

/// Record an installation while stopped, then start the real queue on a disposable checkout.
pub(crate) fn install(w: &mut Workspace, task: &str, report: &str, extra: Option<&str>) {
    w.stop();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    std::fs::create_dir(&repo).unwrap();
    let init = Command::new("git").args(["init", "-q"]).current_dir(&repo).status();
    assert!(init.unwrap().success());
    let repositories = json!({"ac":repo}).to_string();
    std::fs::write(root.join("repositories.json"), repositories).unwrap();
    for file in ["builtin-landing"].into_iter().chain(extra) {
        std::fs::write(root.join(file), "").unwrap();
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;").unwrap();
    db.execute("INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'done')", [task, report]).unwrap();
    w.start();
}

/// Main `worker-b` reads the report notice of `worker-a`'s queue report; `before` then runs, and
/// the queue installs the report.
fn queued(consumer: &str, before: impl Fn(&Workspace, &Overlord)) -> (Workspace, Overlord) {
    queued_after(|_| {}, consumer, before)
}

/// As `queued`, with `first` run before the task is opened.
fn queued_after(
    first: impl Fn(&Workspace),
    consumer: &str,
    before: impl Fn(&Workspace, &Overlord),
) -> (Workspace, Overlord) {
    let mut w = Workspace::new();
    let stand = Overlord::start(&w, main_pane("idle", json!({})));
    w.stop();
    w.start();
    first(&w);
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
    install(&mut w, OWN, "ws-own-report", None);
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

#[test]
fn an_installed_queue_report_reaches_its_judging_main_once_after_its_wait() {
    // A question on the report is a recorded wait: the notice waits with it.
    let (mut w, stand) = queued("worker-b", |w, _| {
        let basis = own_thread(w, "commander")["basis"].clone();
        w.apply("hold","worker-b",json!({"operation":"question","thread":OWN,"basis":basis,"body":"Hold the judgement?","options":["Yes","No"],"respondent":"commander","affects":[],"supersedes":null}));
    });
    until("the notice recorded", || (assess_notices(&w) == 1).then_some(()));
    main_turns(&w, &stand, 1);
    let basis = own_thread(&w, "commander")["basis"].clone();
    w.apply("settle","commander",json!({"operation":"answer","thread":OWN,"question":"hold","basis":basis,"body":"No"}));
    until("main told of its turn", || {
        let posts = stand.posts(200);
        let index = posts.iter().position(|p| p["text"].as_str().unwrap().contains(TOLD))?;
        seen_by_main(&stand, &w, index);
        Some(())
    });
    // The notice's row is never queued; only this Board reading checks that the queue reads `done` alike.
    let state = &own_thread(&w, "worker-b")["status"]["state"];
    assert_eq!(state, "your_assessment", "the Board reads the same turn");
    // Neither queue passes nor a restart repeat the same turn.
    w.stop();
    sql(&w, "INSERT INTO landing_checks VALUES('ws-own-report','{}')");
    w.start();
    queue_pass(&w);
    main_turns(&w, &stand, 2);
    assert_eq!(told(&stand), 1);
    assert_eq!(assess_notices(&w), 1);
}

#[test]
fn a_review_of_the_report_leaves_every_controller_notice_about_it() {
    let review = |w: &Workspace, key: &str| {
        w.apply(key,"worker-b",json!({"operation":"comment","thread":OWN,"landing_review":true,"report":"ws-own-report","body":"Reviewed."}));
    };
    let (w, stand) = queued("worker-b", |w, stand| {
        review(w, "before");
        stand.set(main_pane("working", json!({})));
    });
    until("the notice recorded", || (assess_notices(&w) == 1).then_some(()));
    for (kind, text) in [("failed", "Automatic install failed"), ("held", "Automatic install is held")] {
        sql(&w, &format!("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest)
            SELECT 'install-{kind}-1',thread,actor,'{text}',recorded_at,source,digest FROM workspace_comments WHERE id GLOB 'assess-due-*'"));
    }
    review(&w, "after");
    stand.set(main_pane("idle", json!({})));
    let text = seen_by_main(&stand, &w, 1);
    for kept in [TOLD, "Automatic install failed", "Automatic install is held"] {
        assert!(text.contains(kept), "{kept} missing from {text}");
    }
}

#[test]
fn an_installed_queue_report_judged_by_another_tells_main_nothing() {
    let (w, stand) = queued("commander", |_, _| {});
    main_turns(&w, &stand, 1);
    assert_eq!(assess_notices(&w), 0);
}

/// The seat of a former main follows the role, so the queue tells the current main of its turn.
#[test]
fn an_installed_queue_report_named_to_a_former_main_reaches_the_current_main() {
    let register = |w: &Workspace| {
        w.apply("register-c","commander",json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-c","label":"worker-c"}));
        key(w, "worker-c");
    };
    // `worker-c` holds main for a tenure and `worker-b` returns, so the task names a former main.
    let (w, _stand) = queued_after(register, "worker-c", |w, _| {
        let source = w.show()["comments"][0]["source"].clone();
        for (session, old) in [("worker-c", "main-duty"), ("worker-b", "main-worker-c")] {
            w.apply(&format!("end-{old}"),"commander",json!({"operation":"revoke_commission","commission":old,"reason":"Rotate main"}));
            let duty = format!("main-{session}");
            w.apply(&duty,"commander",json!({"operation":"commission","role":"main","sessions":[session],"scope":{"kind":"company"},"capabilities":["manage","work","assess"],"source":source,"reason":"Fixture main"}));
            w.apply(&format!("bind-{session}"),session,json!({"operation":"bind","commission":duty,"generation":0,"session":session,"reason":"Fixture","evidence":[{"reference":"fixture","observation":"Main is registered."}]}));
        }
    });
    until("the current main's notice recorded", || {
        (assess_notices(&w) == 1).then_some(())
    });
    let state = &own_thread(&w, "worker-b")["status"]["state"];
    assert_eq!(state, "your_assessment", "the Board reads the same turn");
}

#[test]
fn queue_pass_declared_outside_report_reaches_the_current_main() {
    let (mut w, stand, thread, sortie) = taken_by_b();
    w.stop();
    std::fs::write(w.directory.path().join("builtin-landing"), "").unwrap();
    w.start();
    let command = json!({"operation":"report","task":thread,"expected":w.basis(),"sortie":sortie,"summary":"Result","commit":"b".repeat(40),"evidence":[{"reference":"test","observation":"Pass"},{"reference":"ac:outside-queue","observation":"manual PR"}],"gate":{"status":"pass","observation":"verified"}});
    w.apply("report-old", "worker-b", command.clone());
    notice_to_main(&w, &stand, "report-old", &["Outside automatic queue (declared: manual PR)", "manual or private", "return the latest report"]);
    w.apply("report-old", "worker-b", command);
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-c", "report-old")]);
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
        "uncertain:false", "commit:none",
    ]);
    delivered(&w, &stand, &[("worker-b", "request"), ("worker-c", "first-wait")]);
    rotate_main(&w, || {});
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
