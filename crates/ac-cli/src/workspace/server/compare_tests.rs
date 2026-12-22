//! The first screen and one board are read from the rows that decide them. These tests build the
//! same answer from every row and compare the two.
use super::{Actor, App, state};
use crate::workspace::{store, threads};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path, time::SystemTime};

const TASK: &str = "ws-open-task";
const REPORTED: &str = "ws-other-task";

fn app(root: &Path) -> App {
    let views = super::views::Views::default();
    App {
        monitor: super::clock::monitor(root).unwrap(),
        empty: Default::default(),
        root: root.canonicalize().unwrap(),
        origin: String::new(),
        commander_login: None,
        proxy_uid: 0,
        address: "127.0.0.1:1".parse().unwrap(),
        overlord: None,
        host: Default::default(),
        watch: Default::default(),
        started: SystemTime::UNIX_EPOCH,
        push_lock: Default::default(),
        push_generation: Default::default(),
        direct: Default::default(),
        share: super::share::Share::beside(&views),
        views,
        response_perf: super::response_perf::Monitor::start(root),
    }
}

/// The first screen, whole or for one session, or one board with its open conversation.
#[derive(Clone, Copy, Debug)]
enum Read<'a> {
    First(Option<&'a str>),
    Board(&'a str, Option<&'a str>),
}

fn answer(app: &App, viewer: &str, read: Read<'_>, whole: bool) -> Value {
    let (kind, session, scope, thread) = match read {
        Read::First(session) => ("first", session, None, None),
        Read::Board(scope, thread) => ("board", None, Some(scope), thread),
    };
    let turn = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(app.views.turn(kind));
    let owned = |text: Option<&str>| text.map(str::to_owned);
    let screen = state::ScreenHeaders::of(kind == "board", owned(thread), owned(scope));
    let selection = state::Selection::of(session);
    let actor = Actor(viewer.into());
    store::WHOLE.set(whole);
    let under = state::Under::Turn(&turn);
    let built = state::build(app, &actor, &selection, kind, None, &screen, under);
    store::WHOLE.set(false);
    built.unwrap().1.unwrap()
}

/// Leaves out what a narrow answer omits on purpose: who else received a message it does not
/// show, with the attempts, receivers and sessions that only those receipts name.
fn omit(whole: &mut Value, narrow: &Value) {
    let ids = |rows: &Value, key: &str| -> BTreeSet<String> {
        let rows = rows.as_array().into_iter().flatten();
        rows.filter_map(|row| row[key].as_str().map(str::to_owned))
            .collect()
    };
    let shown = ids(&narrow["comments"], "id");
    let kept = narrow["delivery"]["prior_main"].clone();
    let mut cited = BTreeSet::new();
    if let Some(rows) = whole["delivery"]
        .get_mut("prior_main")
        .and_then(Value::as_object_mut)
    {
        rows.retain(|id, row| {
            let keep = shown.contains(id) || !kept[id].is_null();
            if !keep {
                cited.extend(row["attempt"].as_str().map(str::to_owned));
            }
            keep
        });
    }
    let named = narrow.to_string();
    let names = |id: &str| named.contains(&format!("\"{id}\""));
    let retain = |rows: Option<&mut Value>, key: &str, only: Option<&BTreeSet<String>>| {
        if let Some(rows) = rows.and_then(Value::as_array_mut) {
            rows.retain(|row| {
                let id = row[key].as_str().unwrap();
                names(id) || only.is_some_and(|only| !only.contains(id))
            });
        }
    };
    retain(whole["delivery"].get_mut("attempts"), "id", Some(&cited));
    retain(whole["delivery"].get_mut("receivers"), "session", None);
    retain(whole.get_mut("sessions"), "id", None);
}

fn differ(whole: &Value, narrow: &Value, at: &str, found: &mut Vec<String>) {
    match (whole, narrow) {
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
                differ(&whole[key], &narrow[key], &format!("{at}/{key}"), found);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (n, (a, b)) in a.iter().zip(b).enumerate() {
                differ(a, b, &format!("{at}/{n}"), found);
            }
        }
        _ if whole == narrow || at.ends_with("/observed_at") || at.ends_with("_seconds") => {}
        _ => found.push(format!("{at}: whole {whole:.200} narrow {narrow:.200}")),
    }
}

fn same(root: &Path, step: &str, viewers: &[&str], reads: &[Read<'_>]) {
    let app = app(root);
    for viewer in viewers {
        for read in reads {
            let mut whole = answer(&app, viewer, *read, true);
            let narrow = answer(&app, viewer, *read, false);
            omit(&mut whole, &narrow);
            let mut found = vec![];
            differ(&whole, &narrow, "", &mut found);
            assert!(
                found.is_empty(),
                "after {step}, {viewer} at {read:?}: {found:#?}"
            );
        }
    }
}

#[test]
fn a_narrow_answer_says_what_every_row_says_after_each_change() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    if std::env::var_os("AC_NARROW_FIXTURE").is_none() {
        let test = std::thread::current();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test.name().unwrap(), "--nocapture"])
            .env("AC_NARROW_FIXTURE", "1")
            .env("AC_REPOSITORIES", root.join("repositories.json"))
            .env("AC_SLOTS", root.join("slots"))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && said.contains("1 passed"),
            "{child:?}"
        );
        return;
    }
    store::initialize(root).unwrap();
    let db = crate::storage::database(&root.join("journal.sqlite3")).unwrap();
    let apply = |key: &str, actor: &str, command: Value| -> Value {
        let request = json!({"actor":actor,"key":key,"command":command});
        let request = serde_json::from_value(request).unwrap_or_else(|e| panic!("{key}: {e}"));
        store::apply(root, &request, "authenticated_workspace")
            .unwrap_or_else(|e| panic!("{key}: {e}"))
    };
    let basis = |thread: &str| serde_json::to_value(threads::basis(&db, thread).unwrap()).unwrap();
    let expected = |task: &str| basis(task)["task"]["expected"].clone();
    let evidence = json!([{"reference":"fixture","observation":"Seen"}]);
    for id in ["first", "second", "worker"] {
        apply(
            id,
            "commander",
            json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id}),
        );
    }
    let open = |key: &str| {
        apply(
            key,
            "commander",
            json!({"operation":"open","title":format!("Work {key}"),"body":"Do it","requirements":"1. Check it","session":"worker","consumer":"commander"}),
        )
    };
    open("open");
    open("other");
    open("quiet");
    let mission: String = db
        .query_row(
            "SELECT json_extract(document,'$.mission') FROM tasks WHERE id=?1",
            [REPORTED],
            |r| r.get(0),
        )
        .unwrap();
    let source = || -> Value {
        let digest: String = db
            .query_row(
                "SELECT digest FROM workspace_comments WHERE id='open'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        json!({"session":"ac.workspace","event":"open","snapshot":digest})
    };
    let scope = format!("mission:{mission}");
    let about = apply(
        "goal",
        "commander",
        json!({"operation":"discuss","target":{"kind":"mission","id":mission},"body":"About the goal","session":null}),
    );
    let about = about["result"]["thread"].as_str().unwrap().to_owned();
    let boards = [
        Read::First(None),
        Read::First(Some("worker")),
        Read::Board(&scope, Some(TASK)),
        Read::Board("other", Some(REPORTED)),
        Read::Board("other", Some(&about)),
    ];
    let check = |step: &str| same(root, step, &["commander", "first", "worker"], &boards);
    check("open");
    let bind = |key: &str, generation: u64, session: &str| {
        apply(
            key,
            "commander",
            json!({"operation":"bind","commission":"main","generation":generation,"session":session,"reason":"Relief","evidence":evidence}),
        );
    };
    apply(
        "main",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["first","second"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source(),"reason":"Fixture"}),
    );
    bind("bind", 0, "first");
    check("bind");
    apply(
        "matter",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"A separate matter","session":null}),
    );
    apply(
        "plan",
        "first",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"What comes next","session":null}),
    );
    // A goal a session proposes to main keeps its conversation on every other board.
    let proposal = json!({"key":"goal","title":"Shorter waits","intent":"Wait less"});
    let digest = crate::storage::digest(
        &serde_json::to_vec(&json!(["ws-plan-thread", "propose_goal", "goal"])).unwrap(),
    );
    apply(
        &format!("mcp-{digest}"),
        "worker",
        json!({"operation":"comment","thread":"ws-plan-thread","body":format!("Session goal proposal\n{proposal}")}),
    );
    check("propose");
    let board = answer(&app(root), "commander", Read::Board(&scope, None), false);
    assert!(
        json!(board["threads"])
            .to_string()
            .contains("ws-plan-thread")
    );
    apply(
        "note",
        "commander",
        json!({"operation":"comment","thread":TASK,"body":"Use the short form"}),
    );
    check("note");
    apply(
        "corrected",
        "commander",
        json!({"operation":"amend","thread":TASK,"comment":"note","body":"Use the long form"}),
    );
    check("amend");
    apply(
        "grant",
        "commander",
        json!({"operation":"grant","session":"worker","scope":{"kind":"target","key":format!("task:{REPORTED}")},"capabilities":["work"],"source":source(),"reason":"Help"}),
    );
    check("grant");
    apply(
        "asked",
        "first",
        json!({"operation":"question","thread":TASK,"basis":basis(TASK),"body":"Which one?","options":["A","B"],"respondent":"commander","affects":[]}),
    );
    check("question");
    let shown = store::show(root, None, Some("commander")).unwrap();
    let held = json!(shown.questions)[0]["response_basis"].clone();
    apply(
        "answered",
        "commander",
        json!({"operation":"answer","thread":TASK,"question":"asked","basis":held,"body":"A"}),
    );
    check("answer");
    apply(
        "asked-again",
        "first",
        json!({"operation":"question","thread":TASK,"basis":basis(TASK),"body":"Which one now?","options":["A","B"],"respondent":"commander","affects":[]}),
    );
    apply(
        "revise",
        "commander",
        json!({"operation":"revise","task":TASK,"expected":expected(TASK),"title":"Renamed","requirements":"1. Check it twice","consumer":"commander","reason":"Changed"}),
    );
    check("revise");
    apply(
        "frame",
        "first",
        json!({"operation":"frame","thread":TASK,"basis":basis(TASK),"title":"Needs a look","summary":"It waits for the commander.","next":"Decide.","attention":"commander","links":[],"evidence":[]}),
    );
    check("frame");
    apply(
        "promise",
        "first",
        json!({"operation":"promise","thread":TASK,"source":"note","body":"I will finish it","deadline":"2099-01-01T00:00:00Z"}),
    );
    check("promise");
    bind("relief", 1, "second");
    check("relief");
    apply(
        "taken",
        "worker",
        json!({"operation":"take","task":REPORTED,"expected":expected(REPORTED)}),
    );
    // The worker stops at a terminal question while a message waits in a conversation no
    // screen shows.
    let seen = json!({"session":"worker","receiver":"question","label":"","detail":"","observed_at":"2026-12-22T00:00:00.000Z"});
    db.execute(
        "INSERT INTO workspace_receivers(session,document) VALUES ('worker',?1)",
        [seen.to_string()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment)
         SELECT 'worker',c.id,c.recorded_at,(SELECT COALESCE(MAX(sequence),0) FROM workspace_amendments WHERE comment=c.id)
         FROM workspace_comments c WHERE c.id<>'quiet' ON CONFLICT DO UPDATE SET amendment=excluded.amendment",
        [],
    )
    .unwrap();
    check("stop");
    let first = answer(&app(root), "commander", Read::First(None), false);
    let blocked = first["home"]["blocked"].as_array().unwrap();
    assert!(
        blocked
            .iter()
            .any(|row| row["task"] == REPORTED && row["state"] == "stopped"),
        "{blocked:?}"
    );
    apply(
        "report",
        "worker",
        json!({"operation":"report","task":REPORTED,"expected":expected(REPORTED),"sortie":sortie(&db, REPORTED),"summary":"Done","evidence":evidence}),
    );
    check("report");
    apply(
        "assess",
        "commander",
        json!({"operation":"assess","task":REPORTED,"expected":expected(REPORTED),"report":"ws-report","verdict":"accept","summary":"Good","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}),
    );
    check("assess");
    let goals = json!(store::show(root, None, Some("commander")).unwrap().goals);
    let goal = goals
        .as_array()
        .unwrap()
        .iter()
        .find(|goal| goal["mission"] == mission);
    let goal = goal.unwrap();
    assert_eq!(goal["awaiting_outcome"], true);
    apply(
        "concluded",
        "commander",
        json!({"operation":"conclude_goal","mission":mission,"mission_revision":1,"work_key":goal["work_key"],"outcome":"achieved","reason":"It works","evidence":evidence}),
    );
    check("conclude");
    // Another session finishes later, so one session's own last work is not the company's.
    let later = "ws-later-task";
    apply(
        "later",
        "commander",
        json!({"operation":"open","title":"Later","body":"Do it","requirements":"1. Check it","session":"second","consumer":"commander"}),
    );
    crate::storage::database(&root.join("worker-rotation.sqlite"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE worker_runs(session TEXT PRIMARY KEY, task TEXT NOT NULL, agent TEXT NOT NULL, host TEXT NOT NULL) STRICT;
             INSERT INTO worker_runs VALUES ('worker','ws-quiet-task','codex','This machine'),('second','ws-later-task','codex','This machine');",
        )
        .unwrap();
    apply(
        "grant-quiet",
        "commander",
        json!({"operation":"grant","session":"worker","scope":{"kind":"target","key":"task:ws-quiet-task"},"capabilities":["work"],"source":source(),"reason":"Help"}),
    );
    for (task, session, verdict) in [
        ("ws-quiet-task", "worker", "reject"),
        (later, "second", "accept"),
    ] {
        apply(
            &format!("take-{session}"),
            session,
            json!({"operation":"take","task":task,"expected":expected(task)}),
        );
        apply(
            &format!("report-{session}"),
            session,
            json!({"operation":"report","task":task,"expected":expected(task),"sortie":sortie(&db, task),"summary":"Done","evidence":evidence}),
        );
        apply(
            &format!("assess-{session}"),
            "commander",
            json!({"operation":"assess","task":task,"expected":expected(task),"report":format!("ws-report-{session}"),"verdict":verdict,"summary":"Read","evidence":[{"reference":"fixture","observation":"Counterexample: Lost input.\nRuled out by checking input."}]}),
        );
    }
    check("last work");
    let own = answer(&app(root), "worker", Read::First(Some("worker")), false);
    let last = &own["seat"]["machines"][0]["agents"];
    assert!(last.to_string().contains("ws-quiet-task"), "{last}");
    assert_eq!(own["home"]["recent"]["task"], REPORTED);
    apply(
        "reopened",
        "commander",
        json!({"operation":"revise","task":REPORTED,"expected":expected(REPORTED),"title":"Again","requirements":"1. Check it again","consumer":"commander","reason":"Reopened"}),
    );
    check("reopen");
    apply(
        "revoke",
        "commander",
        json!({"operation":"revoke_commission","commission":"main","reason":"Done"}),
    );
    check("revoke");
    let whole = answer(
        &app(root),
        "commander",
        Read::Board("other", Some(TASK)),
        true,
    );
    assert!(whole["comments"].to_string().contains("Use the long form"));
}

fn sortie(db: &rusqlite::Connection, task: &str) -> Value {
    let task: String = db
        .query_row(
            "SELECT json_extract(document,'$.current_sortie') FROM tasks WHERE id=?1",
            [task],
            |r| r.get(0),
        )
        .unwrap();
    json!(task)
}

/// Prints the CPU time and size of each answer over a private copy of a real store.
#[test]
#[ignore = "reads the store copy named by AC_COMPARE_STORE"]
fn measure() {
    let var = |name: &str| std::env::var(name).unwrap();
    let app = app(Path::new(&var("AC_COMPARE_STORE")));
    let (scope, thread) = (var("AC_SCOPE"), var("AC_THREAD"));
    let cpu = || {
        let t = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
        t.tv_sec * 1000 + t.tv_nsec / 1_000_000
    };
    for whole in [true, false] {
        for board in [
            Read::First(None),
            Read::Board(&scope, None),
            Read::Board(&scope, Some(&thread)),
        ] {
            let at = cpu();
            let value = answer(&app, &var("AC_VIEWERS"), board, whole);
            let took = cpu() - at;
            println!(
                "whole {whole} {board:?}: {took} ms, {} bytes",
                value.to_string().len()
            );
        }
    }
}

/// A brief is written with its row, and a start fills in what another program left out.
#[test]
fn briefs_follow_their_rows_and_every_start_fills_them_again() {
    let dir = tempfile::tempdir().unwrap();
    store::initialize(dir.path()).unwrap();
    let db = crate::storage::database(&dir.path().join("journal.sqlite3")).unwrap();
    let missing = || -> i64 {
        db.query_row(
            "SELECT (SELECT COUNT(*) FROM (SELECT * FROM workspace_brief_rows EXCEPT SELECT * FROM workspace_briefs))
                  + (SELECT COUNT(*) FROM (SELECT * FROM workspace_briefs EXCEPT SELECT * FROM workspace_brief_rows))",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    let title = || -> String {
        db.query_row("SELECT json_extract(document,'$.revisions[0].title') FROM workspace_briefs WHERE kind='task'", [], |r| r.get(0))
            .unwrap()
    };
    let task = json!({"id":"t","state":{"phase":"pending"},"revisions":[{"title":"One","requirements":"long"}],"reports":[],"assessments":[]});
    let mission =
        json!({"id":"m","revisions":[{"original":{"content":["long"]},"before":[],"after":[]}]});
    db.execute(
        "INSERT INTO missions(id,document) VALUES ('m',?1)",
        [mission.to_string()],
    )
    .unwrap();
    db.execute(
        "INSERT INTO tasks(id,mission,document) VALUES ('t','m',?1)",
        [task.to_string()],
    )
    .unwrap();
    assert_eq!((title().as_str(), missing()), ("One", 0));
    let renamed = task.to_string().replace("One", "Two");
    db.execute("UPDATE tasks SET document=?1", [&renamed])
        .unwrap();
    assert_eq!((title().as_str(), missing()), ("Two", 0));
    // A crash before the commit takes the brief back with its task.
    db.execute_batch("BEGIN").unwrap();
    let lost = task.to_string().replace("One", "Lost");
    db.execute("UPDATE tasks SET document=?1", [&lost]).unwrap();
    assert_eq!(title(), "Lost");
    db.execute_batch("ROLLBACK").unwrap();
    assert_eq!((title().as_str(), missing()), ("Two", 0));
    // The next start repairs a brief that no longer says what its task says.
    db.execute_batch("UPDATE workspace_briefs SET document=json_set(document,'$.revisions[0].title','Old') WHERE kind='task'; DELETE FROM workspace_briefs WHERE kind='mission';")
        .unwrap();
    assert_eq!((title().as_str(), missing()), ("Old", 3));
    store::initialize(dir.path()).unwrap();
    assert_eq!((title().as_str(), missing()), ("Two", 0));
    // A backup from before briefs has neither the table nor what writes it.
    let mut before = String::new();
    for kind in ["trigger", "view", "table"] {
        let named: Vec<String> = db
            .prepare(
                "SELECT name FROM sqlite_schema WHERE type=?1 AND name GLOB 'workspace_brief*'",
            )
            .unwrap()
            .query_map([kind], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(!named.is_empty());
        for name in named {
            before += &format!("DROP {kind} {name};");
        }
    }
    db.execute_batch(&before).unwrap();
    let restored = task.to_string().replace("One", "Restored");
    db.execute("UPDATE tasks SET document=?1", [&restored])
        .unwrap();
    store::initialize(dir.path()).unwrap();
    assert_eq!((title().as_str(), missing()), ("Restored", 0));
    db.execute_batch("DELETE FROM tasks; DELETE FROM missions;")
        .unwrap();
    let left: i64 = db
        .query_row("SELECT COUNT(*) FROM workspace_briefs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}
