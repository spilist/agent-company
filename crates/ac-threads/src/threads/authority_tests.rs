use super::*;
use rusqlite::{Connection, params};
use serde_json::json;

fn setup() -> Connection {
    let mut db = Connection::open_in_memory().unwrap();
    journal::store::begin(&mut db).unwrap().commit().unwrap();
    for id in [
        "plain",
        "active-grant",
        "revoked-grant",
        "active-comm",
        "revoked-comm",
        "w1",
        "w2",
    ] {
        register(
            &db,
            id,
            "codex",
            &format!("prov-{id}"),
            id,
            "2026-01-01T00:00:00Z",
        )
        .unwrap();
    }
    db
}

fn insert_grant(db: &Connection, id: &str, session: &str, capabilities: &[&str], revoked: bool) {
    let doc = json!({
        "id": id,
        "issuer": "commander",
        "acting": null,
        "session": session,
        "scope": {"kind": "company"},
        "capabilities": capabilities,
        "source": {"session": "ac.workspace", "event": "open", "snapshot": "0000"},
        "reason": "test",
        "recorded_at": "2026-01-01T00:00:00Z"
    })
    .to_string();
    let revoked_at = revoked.then_some("2026-01-02T00:00:00Z");
    let revocation_reason = revoked.then_some("done");
    db.execute(
        "INSERT INTO workspace_grants(id,session,document,revoked_at,revocation_reason)
         VALUES (?1,?2,?3,?4,?5)",
        params![id, session, doc, revoked_at, revocation_reason],
    )
    .unwrap();
}

fn insert_commission(
    db: &Connection,
    id: &str,
    sessions: &[&str],
    capabilities: &[&str],
    revoked: bool,
) {
    let doc = json!({
        "id": id,
        "role": "main",
        "sessions": sessions,
        "scope": {"kind": "company"},
        "capabilities": capabilities,
        "source": {"session": "ac.workspace", "event": "open", "snapshot": "0000"},
        "reason": "test",
        "issuer": "commander",
        "recorded_at": "2026-01-01T00:00:00Z"
    })
    .to_string();
    let revoked_at = revoked.then_some("2026-01-02T00:00:00Z");
    let revocation_reason = revoked.then_some("done");
    db.execute(
        "INSERT INTO workspace_commissions(id,role,document,revoked_at,revocation_reason)
         VALUES (?1,'main',?2,?3,?4)",
        params![id, doc, revoked_at, revocation_reason],
    )
    .unwrap();
}

#[test]
fn barred_uses_workspace_grants_session_index_without_full_table_scan() {
    let db = setup();
    let query = format!(
        "EXPLAIN QUERY PLAN SELECT document,revoked_at,revocation_reason \
         FROM workspace_grants {STAND_IN_GRANTS} ORDER BY id"
    );
    let plan: Vec<String> = db
        .prepare(&query)
        .unwrap()
        .query_map(["plain"], |row| row.get::<_, String>(3))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let joined = plan.join("\n");
    assert!(
        joined.contains("SEARCH workspace_grants USING INDEX workspace_grants_session (session=?)"),
        "expected index search on workspace_grants(session):\n{joined}"
    );
    assert!(
        !joined.contains("SCAN workspace_grants"),
        "unexpected full-table scan on workspace_grants:\n{joined}"
    );
}

#[test]
fn barred_follows_active_grant_locks_and_keeps_commission_stand_in_locked() {
    let db = setup();
    insert_grant(&db, "g-plain", "plain", &["work", "create"], false);
    insert_grant(
        &db,
        "g-active",
        "active-grant",
        &["stand_in", "create"],
        false,
    );
    insert_grant(&db, "g-revoked", "revoked-grant", &["stand_in"], true);
    insert_commission(
        &db,
        "c-active",
        &["active-comm"],
        &["stand_in", "work"],
        false,
    );
    insert_commission(&db, "c-revoked", &["revoked-comm"], &["stand_in"], true);

    let all_grants = grants(&db).unwrap();
    let all_commissions = crate::threads::lifecycle::all(&db).unwrap();
    for (actor, barred_expected, ever_held_stand_in) in [
        ("commander", false, false),
        ("plain", false, false),
        ("active-grant", true, true),
        ("revoked-grant", false, true),
        ("active-comm", true, true),
        ("revoked-comm", true, true),
    ] {
        assert_eq!(
            barred(&db, actor).unwrap(),
            barred_expected,
            "actor={actor}"
        );
        assert_eq!(
            stands_in(&all_grants, &all_commissions, actor),
            ever_held_stand_in,
            "stands_in actor={actor}"
        );
    }
}

#[test]
fn stand_in_seat_history_uses_only_valid_grants_not_forbidden_commissions() {
    let db = setup();
    insert_commission(
        &db,
        "c-stand-in",
        &["active-comm"],
        &["stand_in", "work"],
        false,
    );
    let mains = crate::threads::lifecycle::Mains::read(&db).unwrap();
    assert!(!mains.held_stand_in("active-comm"));

    insert_grant(&db, "g-stand-in", "active-grant", &["stand_in"], false);
    let mains = crate::threads::lifecycle::Mains::read(&db).unwrap();
    assert!(mains.held_stand_in("active-grant"));
}

#[test]
fn barred_fails_closed_on_unknown_capabilities_and_malformed_authority_records() {
    let db = setup();
    insert_commission(&db, "c-future", &["w2"], &["future_lock"], false);
    assert!(barred(&db, "w1").is_err());

    let db = setup();
    db.execute(
        "INSERT INTO workspace_commissions(id,role,document) VALUES ('c-incomplete','main',?1)",
        [r#"{"sessions":["w2"],"capabilities":["work"]}"#],
    )
    .unwrap();
    assert!(barred(&db, "w1").is_err());

    let db = setup();
    db.execute(
        "INSERT INTO workspace_grants(id,session,document) VALUES ('g-nonstring','w1',?1)",
        [r#"{"capabilities":[123],"note":"stand_in"}"#],
    )
    .unwrap();
    assert!(barred(&db, "w1").is_err());

    let db = setup();
    db.execute(
        "INSERT INTO workspace_grants(id,session,document) VALUES ('g-incomplete','w1',?1)",
        [r#"{"capabilities":["stand_in"]}"#],
    )
    .unwrap();
    assert!(barred(&db, "w1").is_err());
}

#[test]
fn barred_scopes_grant_deserialization_to_the_checked_session() {
    let db = setup();
    db.execute(
        "INSERT INTO workspace_grants(id,session,document) VALUES ('g-broken','w2',?1)",
        [r#"{"capabilities":["stand_in"]}"#],
    )
    .unwrap();
    assert!(barred(&db, "w2").is_err());
    assert!(!barred(&db, "w1").unwrap());
}
