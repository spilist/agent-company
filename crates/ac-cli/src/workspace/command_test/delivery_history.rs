use super::*;

fn key(w: &Workspace, id: &str) {
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(id)
            .output()
            .unwrap()
            .status
            .success()
    );
}

/// An answer whose question was asked before a main handoff is still selected
/// for the next main: with several pending threads the same read selects the
/// same answer. The handoff sits strictly between the question and the answer.
#[test]
fn an_answer_before_a_main_handoff_is_selected_for_the_next_main_with_several_pending_threads() {
    let w = Workspace::new();
    w.open();
    let thread = "ws-request-task".to_owned();
    key(&w, "worker-a");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "register-c",
        "commander",
        json!({"operation":"register","session":"worker-c","engine":"codex","provider_session":"fixture-c","label":"worker-c"}),
    );
    key(&w, "worker-c");
    w.apply(
        "main-duty",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-c"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main handles returned work"}),
    );
    w.apply(
        "main-binding",
        "worker-c",
        json!({"operation":"bind","commission":"main-duty","generation":0,"session":"worker-c","reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    // Question by the old main, then a second pending input on the same thread
    // so the scan below holds several pending rows.
    let asked = w
        .apply(
            "main-asks",
            "worker-c",
            json!({"operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],"body":"Which boundary?","options":[],"respondent":"worker-b","affects":[],"supersedes":null}),
        )["result"]
        .clone();
    w.apply(
        "worker-b-grant",
        "commander",
        json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work","manage"],"source":source,"reason":"Worker can answer"}),
    );
    key(&w, "worker-b");
    // Handoff: revoke the old commission after the question, bind the next main.
    w.apply(
        "register-e",
        "commander",
        json!({"operation":"register","session":"worker-e","engine":"codex","provider_session":"fixture-e","label":"worker-e"}),
    );
    key(&w, "worker-e");
    w.apply(
        "revoke-main-duty",
        "commander",
        json!({"operation":"revoke_commission","commission":"main-duty","reason":"Rotate main"}),
    );
    w.apply(
        "commission-e",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-e"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"New main"}),
    );
    w.apply(
        "bind-e",
        "worker-e",
        json!({"operation":"bind","commission":"commission-e","generation":0,"session":"worker-e","reason":"New main active","evidence":[{"reference":"fixture","observation":"Registered"}]}),
    );
    // Answer after the handoff; also leave a commander note pending for the
    // worker so the same show holds more than one pending row.
    w.apply(
        "worker-answers",
        "worker-b",
        json!({"operation":"answer","thread":thread,"question":"main-asks","basis":asked["response_basis"],"body":"Whole first use"}),
    );
    w.apply(
        "worker-note",
        "worker-b",
        json!({"operation":"comment","thread":thread,"body":"Worker note for the worker"}),
    );
    let pending = w.show()["delivery"]["pending"].clone();
    assert!(
        pending
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["thread"] == thread && p["session"] == "worker-e"),
        "the answer crossing the handoff is selected for the next main: {pending}"
    );
    let next_main = pending
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["thread"] == thread && p["session"] == "worker-e")
        .unwrap();
    assert!(
        next_main["count"].as_u64().unwrap_or(0) >= 1,
        "the next main has the crossing answer pending: {pending}"
    );
    // A question asked after the revoke is not selected through the revoked
    // commission: the new main asks, the answer is ordinary worker input.
    let asked_after = w
        .apply(
            "next-asks",
            "worker-e",
            json!({"operation":"question","thread":thread,"basis":w.show()["threads"][0]["basis"],"body":"After handoff?","options":[],"respondent":"worker-b","affects":[],"supersedes":null}),
        )["result"]
        .clone();
    w.apply(
        "worker-answers-after",
        "worker-b",
        json!({"operation":"answer","thread":thread,"question":"next-asks","basis":asked_after["response_basis"],"body":"Still whole"}),
    );
    let pending = w.show()["delivery"]["pending"].clone();
    assert!(
        pending
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["thread"] == thread && p["session"] == "worker-e"),
        "the next main keeps pending after the second answer: {pending}"
    );
}

/// Real-size smoke: with installed-size data (thousands of requests, a thousand
/// comments across many threads) one `ac workspace admin-show` stays fast and
/// succeeds. Wall time alone cannot tell the 3b8e549 regression apart on every
/// host, so the deterministic regression catcher is the structural test in
/// delivery/store/tests.rs (per-row request scans must not return) plus the
/// handoff selection test above; restoring the per-comment or per-answer
/// request-log scan fails those. The data is made here; no outside store copy
/// is read.
#[test]
fn a_real_size_show_stays_fast() {
    let mut w = Workspace::new();
    w.open();
    let thread = "ws-request-task".to_owned();
    // A bound main actor with filler comments in its name: the per-comment
    // request-log scan walks the log once per such comment. The thread is
    // assigned elsewhere so both recipients read the same rows.
    let source_before = w.show()["comments"][0]["source"].clone();
    w.apply(
        "gate631-commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source_before,"reason":"Gate main"}),
    );
    w.apply(
        "gate631-bind",
        "worker-a",
        json!({"operation":"bind","commission":"gate631-commission","generation":0,"session":"worker-a","reason":"Gate main active","evidence":[{"reference":"fixture","observation":"Registered"}]}),
    );
    let t = w.show()["threads"][0].clone();
    w.apply(
        "gate631-assign",
        "worker-a",
        json!({"operation":"assign","thread":thread,"generation":t["generation"],"expected":t["basis"]["task"]["expected"],"session":"worker-b","reason":"Gate target"}),
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let source: String = db
        .query_row("SELECT source FROM workspace_comments LIMIT 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    let digest = "a".repeat(64);
    // Installed scale: ~4200 requests, ~1100 comments (probe-store counts),
    // with request bodies at installed size and comments by an actor with no
    // bind, so the scan below cannot stop early. Every filler comment carries
    // its own request row like a real comment, so with the per-comment
    // request-log scan restored each row re-walks the whole request log here
    // (twice, once per recipient). The main brief stays out: the thread is
    // not a main thread, so its commander rows are not hashed per row.
    let filler = format!(
        "{{\"operation\":\"comment\",\"thread\":\"{thread}\",\"body\":\"filler\",\"pad\":\"{}\"}}",
        "x".repeat(1800)
    );
    db.execute("BEGIN", []).unwrap();
    for i in 0..4200 {
        db.execute(
            "INSERT INTO workspace_requests(key, request, receipt) VALUES (?1, ?2, '{}')",
            rusqlite::params![format!("filler-{i}"), filler],
        )
        .unwrap();
    }
    db.execute("COMMIT", []).unwrap();
    // Spread fillers over many threads like the installed store: pending
    // runs one UNREAD scan per thread and recipient, so the per-comment
    // request-log walk multiplies by threads x recipients here.
    db.execute("BEGIN", []).unwrap();
    for i in 0..150 {
        let id = format!("filler-thread-{i}");
        db.execute(
            "INSERT INTO workspace_threads(id, target_key, target, revision, generation, session) VALUES (?1, ?2, '{\"kind\":\"main\"}', 1, 1, 'worker-b')",
            rusqlite::params![id, id],
        )
        .unwrap();
    }
    db.execute("COMMIT", []).unwrap();
    db.execute("BEGIN", []).unwrap();
    for i in 0..150 {
        let id = format!("filler-thread-{i}");
        for j in 0..7 {
            let cid = format!("filler-comment-{i}-{j}");
            db.execute(
                "INSERT INTO workspace_requests(key, request, receipt) VALUES (?1, ?2, '{}')",
                rusqlite::params![cid, filler],
            )
            .unwrap();
            db.execute(
                "INSERT INTO workspace_comments(id, thread, actor, body, recorded_at, source, digest) VALUES (?1, ?2, 'commander', ?3, strftime('%Y-%m-%dT%H:%M:%fZ','now'), ?4, ?5)",
                rusqlite::params![cid, id, format!("filler comment {i}-{j}"), source, digest],
            )
            .unwrap();
        }
    }
    db.execute("COMMIT", []).unwrap();
    drop(db);
    let started = std::time::Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env(
            "AC_REPOSITORIES",
            w.directory.path().join("repositories.json"),
        )
        .args(["workspace", "admin-show"])
        .arg(&w.store)
        .output()
        .unwrap();
    let elapsed = started.elapsed();
    assert!(
        output.status.success(),
        "admin-show on the gate store: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Installed fast path is ~0.7s on a 54M store; 3s leaves margin both ways
    // for a smoke bound. (On the installed store the reverted scan takes
    // seconds more; on synthetic data the planner can differ, which is why
    // the structural test above, not this clock, catches the regression.)
    assert!(
        elapsed < std::time::Duration::from_secs(3),
        "one real-size show took {elapsed:?}"
    );
    let view: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        view["delivery"]["pending"].is_array(),
        "the show still carries pending"
    );
}
