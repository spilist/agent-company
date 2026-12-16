//! A report the three-hour premortem already named while the ac queue held it: once installed,
//! main as its judge hears of the new action once, and a premortem not yet typed gives way to it.
use super::*;

const TOLD: &str = "is installed, and you are its judge";
const PREMORTEM: &str = "Goal premortem";
const REPORT: &str = "ws-report-own";

/// Main `worker-a` judges its own queue report, which is four hours old.
fn queued(w: &Workspace) -> (Connection, String) {
    let main = start(w);
    let goal = w.apply("goal", "worker-a", interpret(w, &main));
    let mission = goal["result"]["object"].as_str().unwrap();
    let mut own = work(w, &main, mission);
    own["consumer"] = json!("worker-a");
    let task = w.apply("work", "worker-a", own)["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let expected = || thread(w, &task)["basis"]["task"]["expected"].clone();
    w.apply(
        "take-own",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected()}),
    );
    w.apply("report-own","worker-a",json!({"operation":"report","task":task,"expected":expected(),"sortie":"ws-take-own","summary":"Delivered.","commit":"1".repeat(40),"gate":{"status":"pass","observation":"Verified"},"evidence":[{"reference":"ac:queue","observation":"routine"}]}));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute("UPDATE tasks SET document=json_set(document,'$.reports[0].recorded_at',strftime('%Y-%m-%dT%H:%M:%fZ','now','-4 hours')) WHERE id=?1",[&task]).unwrap();
    until("premortem registration", || {
        db.prepare("SELECT 1 FROM workspace_schedules WHERE device='goal-premortem'")
            .unwrap()
            .exists([])
            .unwrap()
            .then_some(())
    });
    (db, task)
}

/// The queue records the installation, and the server then runs the ac queue with main's key.
fn install(w: &mut Workspace, db: &Connection, task: &str) {
    w.stop();
    let root = w.directory.path().canonicalize().unwrap();
    let repo = root.join("builtin-checkout");
    std::fs::create_dir(&repo).unwrap();
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status();
    assert!(init.unwrap().success());
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac":repo}).to_string(),
    )
    .unwrap();
    for file in ["serial-queue", "builtin-landing", "queue-handoff"] {
        std::fs::write(root.join(file), "").unwrap();
    }
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('active','done','retry'))) STRICT;").unwrap();
    db.execute(
        "INSERT INTO landing_progress(task,report,status) VALUES(?1,?2,'done')",
        [task, REPORT],
    )
    .unwrap();
    w.start();
}

fn main_pane(state: &str, more: Value) -> Vec<Value> {
    vec![pane("%1", "codex", "fixture-worker-a", state, more)]
}

fn typed(stand: &Overlord, text: &str) -> Vec<String> {
    let posts = stand.posts(200);
    let found = posts
        .iter()
        .filter(|p| p["text"].as_str().unwrap().contains(text));
    found
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Waits for exactly one typed text holding `text`, and lets main see it.
fn seen_once(stand: &Overlord, w: &Workspace, text: &str) {
    let id = until(text, || typed(stand, text).pop());
    stand.set(main_pane(
        "idle",
        json!({"latest_request":format!("Agent Company delivery {id}")}),
    ));
    until("main saw it", || {
        let attempts = w.show()["delivery"]["attempts"].clone();
        let seen = attempts
            .as_array()?
            .iter()
            .any(|a| a["id"] == id.as_str() && a["seen_at"].is_string());
        seen.then_some(())
    });
}

#[test]
fn a_report_named_by_premortem_while_queued_is_told_once_more_when_installed() {
    let mut w = Workspace::new();
    let (db, task) = queued(&w);
    let stand = Overlord::start(&w, main_pane("idle", json!({})));
    let first = sample(&mut w, 1);
    let notice = first["reports"][REPORT]["notice"].clone();
    assert!(notice.is_string(), "{first}");
    seen_once(&stand, &w, PREMORTEM);
    install(&mut w, &db, &task);
    seen_once(&stand, &w, TOLD);
    let again = sample(&mut w, 2);
    assert_eq!(again["reports"][REPORT]["notice"], notice);
    stand.rounds();
    assert_eq!(typed(&stand, PREMORTEM).len(), 1);
    assert_eq!(typed(&stand, TOLD).len(), 1);
}

#[test]
fn a_premortem_not_yet_typed_gives_way_to_the_installed_report_notice() {
    let mut w = Workspace::new();
    let (db, task) = queued(&w);
    let stand = Overlord::start(&w, main_pane("working", json!({})));
    assert!(sample(&mut w, 1)["reports"][REPORT]["notice"].is_string());
    install(&mut w, &db, &task);
    until("the installed report noticed", || {
        let show = w.show();
        let comments = show["comments"].as_array()?.clone();
        let assess = |c: &Value| {
            c["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("assess-due-"))
        };
        comments
            .iter()
            .any(|c| assess(c) && c["thread"] == task.as_str())
            .then_some(())
    });
    stand.set(main_pane("idle", json!({})));
    seen_once(&stand, &w, TOLD);
    stand.rounds();
    stand.rounds();
    assert_eq!(typed(&stand, PREMORTEM).len(), 0);
    assert_eq!(typed(&stand, TOLD).len(), 1);
}
