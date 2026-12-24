use super::{Read, answer, app, beside, same, sortie};
use crate::workspace::{store, threads};
use serde_json::{Value, json};

const RUNNING: &str = "ws-running-task";

#[test]
fn a_narrow_answer_keeps_each_kind_of_row_that_only_one_rule_names() {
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
    let text = |sql: &str| -> String { db.query_row(sql, [], |r| r.get(0)).unwrap() };
    let apply = |key: &str, actor: &str, command: Value| -> Value {
        let request = json!({"actor":actor,"key":key,"command":command});
        let request = serde_json::from_value(request).unwrap_or_else(|e| panic!("{key}: {e}"));
        store::apply(root, &request, "authenticated_workspace")
            .unwrap_or_else(|e| panic!("{key}: {e}"))
    };
    let basis = |thread: &str| serde_json::to_value(threads::basis(&db, thread).unwrap()).unwrap();
    let expected = |task: &str| basis(task)["task"]["expected"].clone();
    let evidence = json!([{"reference":"fixture","observation":"Seen"}]);
    for id in ["main", "worker"] {
        apply(
            id,
            "commander",
            json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id}),
        );
    }
    for key in ["running", "waiting"] {
        apply(
            key,
            "commander",
            json!({"operation":"open","title":format!("Work {key}"),"body":"Do it","requirements":"1. Check it","session":"worker","consumer":"commander"}),
        );
    }
    let source = json!({"session":"ac.workspace","event":"running","snapshot":text("SELECT digest FROM workspace_comments WHERE id='running'")});
    apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["main"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":source,"reason":"Fixture"}),
    );
    apply(
        "bind",
        "commander",
        json!({"operation":"bind","commission":"commission","generation":0,"session":"main","reason":"Start","evidence":evidence}),
    );
    let task = json!({"kind":"task","id":"ws-waiting-task"});
    for (key, target) in [
        ("aside", json!({"kind":"main"})),
        ("matter", json!({"kind":"main"})),
        ("page", json!({"kind":"main"})),
        ("beside", task),
    ] {
        apply(
            key,
            "main",
            json!({"operation":"discuss","target":target,"body":key,"session":null}),
        );
    }
    let waiting =
        text("SELECT json_extract(document,'$.mission') FROM tasks WHERE id='ws-waiting-task'");
    let scope = format!("mission:{waiting}");
    let boards = [
        Read::First(None),
        Read::Board("other", None),
        Read::Board("other", Some("ws-aside-thread")),
        Read::Board(&scope, None),
    ];
    let check = |step: &str| same(root, step, &["commander"], &boards);
    let ask = |key: &str, thread: &str, affects: Value, supersedes: Option<&str>| {
        apply(
            key,
            "main",
            json!({"operation":"question","thread":thread,"basis":basis(thread),"body":format!("Ask {key}?"),"options":["A","B"],"respondent":"commander","affects":affects,"supersedes":supersedes}),
        );
    };
    let settle = |question: &str, thread: &str| {
        apply(
            &format!("{question}-answer"),
            "commander",
            json!({"operation":"answer","thread":thread,"question":question,"basis":basis(thread),"body":"A"}),
        );
    };
    let withdraw = |question: &str, thread: &str| {
        apply(
            &format!("{question}-withdrawn"),
            "main",
            json!({"operation":"withdraw_question","thread":thread,"question":question,"reason":"Settled elsewhere"}),
        );
    };
    let held = || {
        let first = answer(&app(root), "commander", Read::First(None), true);
        let blocked = first["home"]["blocked"].as_array().unwrap();
        blocked
            .iter()
            .any(|row| row["task"] == RUNNING && row["state"] == "on_hold")
    };

    ask("settled", "ws-matter-thread", json!([]), None);
    settle("settled", "ws-matter-thread");
    check("a settled question on the drawn board");

    apply(
        "raised",
        "main",
        json!({"operation":"frame","thread":"ws-aside-thread","basis":basis("ws-aside-thread"),"title":"Look here","summary":"It waits.","next":"Decide.","attention":"commander","links":[],"evidence":[]}),
    );
    check("an interpretation raised to the commander");

    ask("earlier", "ws-aside-thread", json!([]), None);
    settle("earlier", "ws-aside-thread");
    ask("replacing", "ws-aside-thread", json!([]), Some("earlier"));
    check("a replaced question");

    let page = apply(
        "conclusion",
        "main",
        json!({"operation":"propose","thread":"ws-page-thread","basis":basis("ws-page-thread"),"title":"Conclusion","markdown":"It holds.","critique":{"required":0,"reason":"Fixture","exception":null}}),
    );
    apply(
        "published",
        "commander",
        json!({"operation":"publish","thread":"ws-page-thread","proposal":"conclusion","digest":page["result"]["digest"]}),
    );
    check("a published page");
    let [screen, _] = beside::built(&app(root), "commander", None);
    assert_eq!(screen["wiki"]["publications"][0]["id"], "published");
    let sent = json!({"id":"sent","thread":RUNNING,"session":"worker","provider_session":"fixture-worker","generation":1,"messages":[{"id":"running","digest":text("SELECT digest FROM workspace_comments WHERE id='running'")}]});
    db.execute(
        "INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at) VALUES ('sent',?1,'worker',1,?2,'2026-12-22T00:00:00.000Z')",
        [RUNNING, &sent.to_string()],
    )
    .unwrap();
    check("a delivery attempt");
    let [screen, _] = beside::built(&app(root), "commander", None);
    assert_eq!(screen["delivery"]["attempts"][0]["id"], "sent");

    crate::storage::database(&root.join("worker-rotation.sqlite"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE worker_runs(session TEXT PRIMARY KEY, task TEXT NOT NULL, agent TEXT NOT NULL, host TEXT NOT NULL) STRICT;
             INSERT INTO worker_runs VALUES ('worker','ws-running-task','codex','This machine');",
        )
        .unwrap();
    ask("undelivered", "ws-beside-thread", json!([]), None);
    settle("undelivered", "ws-beside-thread");
    let lost = json!({"session":"main","receiver":"unmatched","label":"","detail":"","observed_at":"2026-12-22T00:00:00.000Z"});
    db.execute(
        "INSERT INTO workspace_receivers(session,document) VALUES ('main',?1)",
        [lost.to_string()],
    )
    .unwrap();
    check("a main nobody can reach");
    db.execute("DELETE FROM workspace_receivers", []).unwrap();

    apply(
        "grant",
        "commander",
        json!({"operation":"grant","session":"worker","scope":{"kind":"target","key":format!("task:{RUNNING}")},"capabilities":["work"],"source":source,"reason":"Help"}),
    );
    apply(
        "taken",
        "worker",
        json!({"operation":"take","task":RUNNING,"expected":expected(RUNNING)}),
    );
    check("requirements of work under way");

    apply(
        "report",
        "worker",
        json!({"operation":"report","task":RUNNING,"expected":expected(RUNNING),"sortie":sortie(&db, RUNNING),"summary":"Done","evidence":evidence}),
    );
    assert!(!held());
    let affected = json!([{"kind":"task","id":RUNNING}]);
    ask("first-ask", "ws-matter-thread", affected.clone(), None);
    ask(
        "second-ask",
        "ws-matter-thread",
        affected,
        Some("first-ask"),
    );
    settle("second-ask", "ws-matter-thread");
    assert!(!held());
    check("an answer elsewhere that frees a report");
    ask("own", RUNNING, json!([]), None);
    withdraw("own", RUNNING);
    assert!(held());
    check("a withdrawn question that holds its report");
    let goal = apply(
        "goal",
        "commander",
        json!({"operation":"discuss","target":{"kind":"mission","id":waiting},"body":"About the goal","session":null}),
    );
    let goal = goal["result"]["thread"].as_str().unwrap();
    for key in ["zeta", "alpha"] {
        let task = apply(
            key,
            "commander",
            json!({"operation":"work","thread":goal,"basis":basis(goal),"mission":waiting,"mission_revision":1,"title":key,"requirements":"1. Check it","consumer":"commander","session":"main"}),
        );
        let task = task["result"]["object"].as_str().unwrap();
        apply(
            &format!("take-{key}"),
            "main",
            json!({"operation":"take","task":task,"expected":expected(task)}),
        );
        apply(
            &format!("report-{key}"),
            "main",
            json!({"operation":"report","task":task,"expected":expected(task),"sortie":sortie(&db, task),"summary":"Done","evidence":evidence}),
        );
    }
    let read = Read::Board(&scope, Some(goal));
    same(root, "two reports of one goal", &["commander"], &[read]);
    let view = answer(&app(root), "commander", read, false);
    let cards = view["wiki"]["report_reviews"].as_array().unwrap();
    let reports: Vec<_> = cards.iter().map(|card| &card["report"]).collect();
    assert_eq!(reports, ["ws-report-zeta", "ws-report-alpha"]);
}
