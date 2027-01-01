use super::*;

#[path = "cron_orphan.rs"]
mod cron_orphan;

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
    let bare = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    bare.execute(
        "UPDATE workspace_threads SET route_role=NULL,session='worker-b' WHERE id=?1",
        [&task],
    )
    .unwrap();
    let explicit = thread(&w, &task);
    w.reject("no-grant-no-give-back", "worker-b", json!({"operation":"return_thread","thread":task,"generation":explicit["generation"],"session":"worker-b"}));
    bare.execute(
        "UPDATE workspace_threads SET route_role='main',session='worker-a' WHERE id=?1",
        [&task],
    )
    .unwrap();
    drop(bare);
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
    w.apply("standing-wait", "worker-b", json!({"operation":"wait","task":task,"expected":current,"sortie":taken["result"]["key"],"reason":"Fixture waits for an observation","resume_when":"The observation exists","uncertain":true}));
    let held = thread(&w, &task);
    let give_back = |session: &str| json!({"operation":"return_thread","thread":task,"generation":held["generation"],"session":session});
    w.reject("not-its-own-route", "worker-b", give_back("worker-a"));
    w.apply("give-back", "worker-b", give_back("worker-b"));
    let returned = thread(&w, &task);
    assert_eq!(returned["session"], "worker-a");
    assert_eq!(returned["route_role"], "main");
    w.reject("stale-give-back", "worker-b", give_back("worker-b"));
}

#[path = "company_pickup_routes.rs"]
mod routes;

#[cfg(target_os = "linux")]
#[path = "company_pickup_narrow.rs"]
mod narrow;
