use super::*;

#[test]
fn company_member_can_claim_main_role_ready_work_without_stealing_explicit_routes() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.reject(
        "no-standing-grant",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    w.apply("standing-worker", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing worker may take ready work."}));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_threads SET route_role=NULL WHERE id=?1",
        [&task],
    )
    .unwrap();
    w.reject(
        "explicit-main-is-not-available",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    db.execute(
        "UPDATE workspace_threads SET route_role='main',session='worker-b' WHERE id=?1",
        [&task],
    )
    .unwrap();
    w.reject(
        "stale-main-binding",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    db.execute(
        "UPDATE workspace_threads SET session='worker-a' WHERE id=?1",
        [&task],
    )
    .unwrap();
    db.execute_batch("CREATE TRIGGER fail_route BEFORE UPDATE OF session ON workspace_threads BEGIN SELECT RAISE(ABORT,'test route failure'); END;").unwrap();
    w.reject(
        "failed-route-rolls-back-claim",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    db.execute_batch("DROP TRIGGER fail_route;").unwrap();
    assert_eq!(thread(&w, &task)["basis"]["task"]["expected"], expected);
    let taken = w.apply(
        "standing-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    assert_eq!(thread(&w, &task)["session"], "worker-b");
    assert!(thread(&w, &task)["route_role"].is_null());
    w.reject(
        "stale-competing-take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let current = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply("standing-wait", "worker-b", json!({"operation":"wait","task":task,"expected":current,"sortie":taken["result"]["key"],"reason":"Fixture waits for an observation","resume_when":"The observation exists","uncertain":false}));
}
