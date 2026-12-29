use super::{Workspace, forget_recorded_route, task_thread};
use serde_json::{Value, json};

fn thread_row(w: &Workspace, thread: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()
        .clone()
}

fn assert_recorded_main_route(w: &Workspace, id: &str, expected: i64) {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let route: i64 = db
        .query_row(
            "SELECT json_extract(source,'$.record.main_route') FROM workspace_comments WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(route, expected, "recorded main_route for {id}");
}

fn assert_handover(w: &Workspace, id: &str, origin: &str) {
    let view = w.show_as("worker-b");
    let handover = view["main_brief"]["handover"].as_array().unwrap();
    assert_eq!(handover.len(), 1, "{handover:?}");
    assert_eq!(handover[0]["id"], id);
    assert_eq!(handover[0]["origin"], origin);
}

fn waiting_main_task(w: &Workspace, prefix: &str) -> (String, String) {
    let prereq = w.apply(
        &format!("{prefix}-prereq"),
        "commander",
        json!({"operation":"open","title":"Prerequisite","body":"Work.","requirements":"None.","session":null,"consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let prereq_sortie = w.apply(
        &format!("{prefix}-take-prereq"),
        "worker-a",
        json!({"operation":"take","task":prereq,"expected":w.basis_for(&prereq)}),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        &format!("{prefix}-report-prereq"),
        "worker-a",
        json!({"operation":"report","task":prereq,"expected":w.basis_for(&prereq),"sortie":prereq_sortie,"summary":"Prerequisite done.","evidence":[{"reference":"fixture","observation":"Prerequisite work observed."}]}),
    );
    w.apply(
        &format!("{prefix}-accept-prereq"),
        "commander",
        json!({"operation":"assess","task":prereq,"expected":w.basis_for(&prereq),"report":format!("ws-{prefix}-report-prereq"),"verdict":"accept","summary":"Accepted.","evidence":[{"reference":"fixture","observation":"Counterexample: Prerequisite remains unaccepted.\nRuled out by the accepted prerequisite report."}]}),
    );
    let task = w.apply(
        &format!("{prefix}-task"),
        "commander",
        json!({"operation":"open","title":"Waiting main task","body":"Work.","requirements":"None.","session":null,"consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = task_thread(w, &task);
    let sortie = w.apply(
        &format!("{prefix}-take-ready"),
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    )["result"]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    w.apply(
        &format!("{prefix}-wait"),
        "worker-a",
        json!({"operation":"wait","task":task,"expected":w.basis_for(&task),"sortie":sortie,"after":[prereq],"reason":"Wait for prerequisite.","resume_when":"Prerequisite accepted.","uncertain":false}),
    );
    (task, thread)
}

#[test]
fn a_take_of_a_waiting_main_task_changes_the_legacy_route() {
    let w = Workspace::new();
    let main_thread = crate::conversation::start(&w);
    w.apply(
        "legacy-before-waiting-take",
        "worker-a",
        json!({"operation":"comment","thread":main_thread,"body":"Legacy handover before waiting take."}),
    );
    forget_recorded_route(&w, "legacy-before-waiting-take");
    let (task, thread) = waiting_main_task(&w, "waiting-main");
    w.apply(
        "take-waiting-main",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply(
        "legacy-after-waiting-take",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Post-take main comment must not be the handover."}),
    );
    forget_recorded_route(&w, "legacy-after-waiting-take");
    w.apply(
        "bind-b-after-waiting-take",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "legacy-before-waiting-take", "last");
}

#[test]
fn a_legacy_comment_after_a_recovered_return_is_main_routed() {
    let w = Workspace::new();
    let _main_thread = crate::conversation::start(&w);
    let task = w.apply(
        "recovered-task",
        "commander",
        json!({"operation":"open","title":"Recovered task","body":"Work.","requirements":"None.","session":"worker-b","consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = task_thread(&w, &task);
    let row = thread_row(&w, &thread);
    w.apply(
        "assign-before-recovery",
        "commander",
        json!({"operation":"assign","thread":thread,"generation":row["generation"],"expected":row["basis"]["task"]["expected"],"session":"worker-b","reason":"Keep worker route before recovery"}),
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let through: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(sequence),0) FROM workspace_comments WHERE thread=?1",
            [&thread],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT OR IGNORE INTO workspace_returns(thread,session,through_sequence) VALUES (?1,'worker-b',?2)",
        rusqlite::params![thread, through],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_threads SET session='worker-a',route_role='main' WHERE id=?1",
        [&thread],
    )
    .unwrap();
    drop(db);
    w.apply(
        "legacy-after-recovery",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy note after recovered return."}),
    );
    forget_recorded_route(&w, "legacy-after-recovery");
    w.apply(
        "bind-b-after-recovery",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "legacy-after-recovery", "last");
}

#[test]
fn a_take_after_revision_keeps_the_legacy_main_route() {
    let w = Workspace::new();
    let _main_thread = crate::conversation::start(&w);
    let (task, thread) = waiting_main_task(&w, "revise");
    w.apply(
        "revise-return-ready",
        "commander",
        json!({"operation":"revise","task":task,"expected":w.basis_for(&task),"title":"Revise waiting task","requirements":"None.","consumer":"commander","reason":"Back to ready"}),
    );
    w.apply(
        "revise-take-ready-again",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply(
        "revise-legacy-after-take",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy main note after revised take."}),
    );
    forget_recorded_route(&w, "revise-legacy-after-take");
    w.apply(
        "revise-bind-b",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "revise-legacy-after-take", "last");
}

#[test]
fn a_marked_handover_without_a_recorded_route_still_surfaces() {
    let w = Workspace::new();
    let thread = crate::conversation::start(&w);
    w.apply(
        "legacy-marked-handover",
        "worker-a",
        json!({"operation":"comment","thread":thread,"handover":true,"body":"Marked legacy handover."}),
    );
    forget_recorded_route(&w, "legacy-marked-handover");
    w.apply(
        "bind-b-marked-legacy",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "legacy-marked-handover", "marked");
}

#[test]
fn a_recovered_legacy_route_is_stable_across_a_later_assignment() {
    let w = Workspace::new();
    let _main_thread = crate::conversation::start(&w);
    let task = w.apply(
        "recovered-stable-task",
        "commander",
        json!({"operation":"open","title":"Recovered stable task","body":"Work.","requirements":"None.","session":"worker-b","consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = task_thread(&w, &task);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let through: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(sequence),0) FROM workspace_comments WHERE thread=?1",
            [&thread],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT OR IGNORE INTO workspace_returns(thread,session,through_sequence) VALUES (?1,'worker-b',?2)",
        rusqlite::params![thread, through],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_threads SET session='worker-a',route_role='main' WHERE id=?1",
        [&thread],
    )
    .unwrap();
    drop(db);
    w.apply(
        "legacy-after-recovery-before-assign",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy main note before later assignment."}),
    );
    forget_recorded_route(&w, "legacy-after-recovery-before-assign");
    let row = thread_row(&w, &thread);
    w.apply(
        "assign-after-recovered-comment",
        "commander",
        json!({"operation":"assign","thread":thread,"generation":row["generation"],"expected":row["basis"]["task"]["expected"],"session":"worker-b","reason":"Assign after recovered comment"}),
    );
    w.apply(
        "bind-b-after-recovered-assign",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "legacy-after-recovery-before-assign", "last");
}

#[test]
fn a_recovered_route_assigned_away_before_comment_does_not_surface() {
    let w = Workspace::new();
    let main_thread = crate::conversation::start(&w);
    w.apply(
        "recovered-assigned-main-handover",
        "worker-a",
        json!({"operation":"comment","thread":main_thread,"body":"Real legacy handover on the main route."}),
    );
    forget_recorded_route(&w, "recovered-assigned-main-handover");
    let task = w.apply(
        "recovered-assigned-task",
        "commander",
        json!({"operation":"open","title":"Recovered assigned task","body":"Work.","requirements":"None.","session":"worker-b","consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = task_thread(&w, &task);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let through: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(sequence),0) FROM workspace_comments WHERE thread=?1",
            [&thread],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT OR IGNORE INTO workspace_returns(thread,session,through_sequence) VALUES (?1,'worker-b',?2)",
        rusqlite::params![thread, through],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_threads SET session='worker-a',route_role='main' WHERE id=?1",
        [&thread],
    )
    .unwrap();
    drop(db);
    let row = thread_row(&w, &thread);
    w.apply(
        "assign-away-after-recovery",
        "commander",
        json!({"operation":"assign","thread":thread,"generation":row["generation"],"expected":row["basis"]["task"]["expected"],"session":"worker-b","reason":"Worker route after recovery"}),
    );
    w.apply(
        "worker-route-comment-after-recovery",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Worker-route comment must not surface after later return."}),
    );
    forget_recorded_route(&w, "worker-route-comment-after-recovery");
    let row = thread_row(&w, &thread);
    w.apply(
        "return-later-after-recovery-comment",
        "commander",
        json!({"operation":"return_thread","thread":thread,"session":"worker-b","generation":row["generation"]}),
    );
    w.apply(
        "bind-b-after-recovered-assigned",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "recovered-assigned-main-handover", "last");
}

#[test]
fn a_recovered_route_with_assign_and_revoke_survives_a_later_assign() {
    let w = Workspace::new();
    let _main_thread = crate::conversation::start(&w);
    let task = w.apply(
        "revoked-stable-task",
        "commander",
        json!({"operation":"open","title":"Revoked stable task","body":"Work.","requirements":"None.","session":"worker-b","consumer":"commander"}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let thread = task_thread(&w, &task);
    let row = thread_row(&w, &thread);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "worker-b-grant",
        "commander",
        json!({"operation":"grant","session":"worker-b","scope":{"kind":"target","key":format!("task:{thread}")},"capabilities":["work"],"source":source,"reason":"Started as a worker for this task"}),
    );
    w.apply(
        "assign-before-revoke-recovery",
        "commander",
        json!({"operation":"assign","thread":thread,"generation":row["generation"],"expected":row["basis"]["task"]["expected"],"session":"worker-b","reason":"Assigned before revoke"}),
    );
    w.apply(
        "revoke-before-recovery",
        "commander",
        json!({"operation":"revoke","grant":"worker-b-grant","reason":"The worker session ended"}),
    );
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    let through: i64 = db
        .query_row(
            "SELECT COALESCE(MAX(sequence),0) FROM workspace_comments WHERE thread=?1",
            [&thread],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT OR IGNORE INTO workspace_returns(thread,session,through_sequence) VALUES (?1,'worker-b',?2)",
        rusqlite::params![thread, through],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_threads SET session='worker-a',route_role='main' WHERE id=?1",
        [&thread],
    )
    .unwrap();
    drop(db);
    w.apply(
        "take-ready-after-revoke-recovery",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply(
        "legacy-after-revoke-recovery",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy main note after revoke recovery and ready take."}),
    );
    forget_recorded_route(&w, "legacy-after-revoke-recovery");
    let row = thread_row(&w, &thread);
    w.apply(
        "assign-away-after-legacy-comment",
        "commander",
        json!({"operation":"assign","thread":thread,"generation":row["generation"],"expected":row["basis"]["task"]["expected"],"session":"worker-b","reason":"Later assignment"}),
    );
    w.apply(
        "bind-b-after-later-assign",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "legacy-after-revoke-recovery", "last");
}

#[test]
fn an_interpret_resets_a_waiting_task_before_a_legacy_take() {
    let w = Workspace::new();
    let main_thread = crate::conversation::start(&w);
    w.apply(
        "handover-before-interpret-take",
        "worker-a",
        json!({"operation":"comment","thread":main_thread,"body":"Main handover before interpret and waiting take."}),
    );
    forget_recorded_route(&w, "handover-before-interpret-take");
    let (task, thread) = waiting_main_task(&w, "interp");
    let show = w.show();
    let mission = show["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task.as_str())
        .unwrap()["mission"]
        .as_str()
        .unwrap()
        .to_owned();
    let source = show["comments"][0]["source"].clone();
    let main_basis = show["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == main_thread.as_str())
        .unwrap()["basis"]
        .clone();
    w.apply(
        "interp-revise-mission",
        "commander",
        json!({"operation":"interpret","thread":main_thread,"basis":main_basis,"mission":mission,"mission_revision":1,"title":"Waiting task","intent":"Updated intent.","source":source,"reason":"Clarify mission"}),
    );
    w.apply(
        "interp-take-waiting",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply(
        "interp-post-take-comment",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Post-take comment must not replace handover."}),
    );
    assert_recorded_main_route(&w, "interp-post-take-comment", 1);
    forget_recorded_route(&w, "interp-post-take-comment");
    w.apply(
        "interp-bind-b",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "interp-post-take-comment", "last");
}

#[test]
fn a_side_thread_assign_resets_the_task_phase_for_a_legacy_take() {
    let w = Workspace::new();
    let _main_thread = crate::conversation::start(&w);
    let (task, thread) = waiting_main_task(&w, "side");
    let side = w.apply(
        "side-discuss",
        "commander",
        json!({"operation":"discuss","target":{"kind":"task","id":task},"body":"Side thread.","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let side_row = thread_row(&w, &side);
    w.apply(
        "assign-side",
        "commander",
        json!({"operation":"assign","thread":side,"generation":side_row["generation"],"expected":w.basis_for(&task),"session":"worker-b","reason":"Revise task from side thread"}),
    );
    w.apply(
        "side-take-returned",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
    );
    w.apply(
        "side-legacy-after-take",
        "worker-a",
        json!({"operation":"comment","thread":thread,"body":"Legacy main note after side-thread assign and take."}),
    );
    assert_recorded_main_route(&w, "side-legacy-after-take", 1);
    forget_recorded_route(&w, "side-legacy-after-take");
    w.apply(
        "side-bind-b",
        "worker-b",
        crate::conversation::binding(1, "worker-b"),
    );
    assert_handover(&w, "side-legacy-after-take", "last");
}
