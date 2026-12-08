use super::generated::{self, Action, Facts, allowed};
use serde_json::json;

#[test]
fn generated_authority_matches_lean_across_each_fact_and_pair() {
    let actions = [
        (Action::Register, "Register"),
        (Action::Grant, "Grant"),
        (Action::Revoke, "Revoke"),
        (Action::Open, "Open"),
        (Action::Discuss, "Discuss"),
        (Action::Context, "Context"),
        (Action::Comment, "Comment"),
        (Action::Assign, "Assign"),
        (Action::Take, "Take"),
        (Action::Report, "Report"),
        (Action::Wait, "Wait"),
        (Action::Assess, "Assess"),
        (Action::Revise, "Revise"),
        (Action::Cancel, "Cancel"),
        (Action::Acknowledge, "Acknowledge"),
        (Action::Propose, "Propose"),
        (Action::Review, "Review"),
        (Action::Dispose, "Dispose"),
        (Action::Publish, "Publish"),
        (Action::Commission, "Commission"),
        (Action::RevokeCommission, "RevokeCommission"),
        (Action::Bind, "Bind"),
        (Action::Frame, "Frame"),
        (Action::Question, "Question"),
        (Action::Answer, "Answer"),
        (Action::Interpret, "Interpret"),
        (Action::Work, "Work"),
        (Action::Reconcile, "Reconcile"),
        (Action::AttestSource, "AttestSource"),
    ];
    let mut masks = std::collections::BTreeSet::from([0, 262143]);
    for i in 0..18 {
        for j in 0..18 {
            let mask = (1 << i) | (1 << j);
            masks.insert(mask);
            masks.insert(262143 ^ mask);
        }
    }
    let mut cases = vec![];
    let mut results = vec![];
    for (action, name) in actions {
        for &bits in &masks {
            let b = |i| bits & (1 << i) != 0;
            let facts = Facts {
                authenticated: b(0),
                commander: b(1),
                session: b(2),
                participant: b(3),
                create: b(4),
                work: b(5),
                manage: b(6),
                assess: b(7),
                publish: b(8),
                routed: b(9),
                basis: b(10),
                covered: b(11),
                previous: b(12),
                proposal: b(13),
                reviewed: b(14),
                lifecycle: b(15),
                enrolled: b(16),
                respondent: b(17),
            };
            cases.push(json!({"action":name,"authenticated":facts.authenticated,"commander":facts.commander,"session":facts.session,"participant":facts.participant,"create":facts.create,"work":facts.work,"manage":facts.manage,"assess":facts.assess,"publish":facts.publish,"routed":facts.routed,"basis":facts.basis,"covered":facts.covered,"previous":facts.previous,"proposal":facts.proposal,"reviewed":facts.reviewed,"lifecycle":facts.lifecycle,"enrolled":facts.enrolled,"respondent":facts.respondent}));
            results.push(allowed(action, facts));
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>("journal", "workspace-eval", &cases)
    );
}
#[test]
fn generated_grant_and_review_predicates_match_lean_exhaustively() {
    let mut cases = vec![];
    let mut results = vec![];
    for bits in 0..16 {
        let b = |i| bits & (1 << i) != 0;
        cases.push(json!({"actor":b(0),"scope":b(1),"capability":b(2),"revoked":b(3)}));
        results.push(generated::granted(b(0), b(1), b(2), b(3)));
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>("journal", "grant-eval", &cases)
    );
    cases.clear();
    results.clear();
    for bits in 0..64 {
        let b = |i| bits & (1 << i) != 0;
        cases.push(json!({"subject":b(0),"independent":b(1),"complete":b(2),"available":b(3),"disposed":b(4),"blockers":b(5)}));
        results.push(generated::review_eligible(
            b(0),
            b(1),
            b(2),
            b(3),
            b(4),
            b(5),
        ));
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>("journal", "review-eval", &cases)
    );
    cases.clear();
    results.clear();
    for required in 0..5 {
        for eligible in 0..5 {
            for blockers in [false, true] {
                cases.push(json!({"required":required,"eligible":eligible,"blockers":blockers}));
                results.push(generated::review_ready(required, eligible, blockers));
            }
        }
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>(
            "journal",
            "review-count-eval",
            &cases
        )
    );
}

#[test]
fn standing_authority_matches_lean_including_replaced_and_revoked_bindings() {
    let mut cases = vec![];
    let mut results = vec![];
    for bits in 0..64 {
        let b = |i| bits & (1 << i) != 0;
        cases.push(json!({"actor":b(0),"scope":b(1),"capability":b(2),"revoked":b(3),"generation":b(4),"enrolled":b(5)}));
        results.push(generated::commissioned(b(0), b(1), b(2), b(3), b(4), b(5)));
    }
    assert_eq!(
        results,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>("journal", "commission-eval", &cases)
    );
}

#[test]
fn provider_kind_matches_lean_for_boundaries_and_all_ascii_pairs() {
    let mut cases: Vec<String> = vec![
        "".into(),
        "a".into(),
        "muse".into(),
        "future-cli2".into(),
        "a--b".into(),
        "a-".into(),
        "A".into(),
        "a/b".into(),
        "한".into(),
        "a".repeat(64),
        "a".repeat(65),
    ];
    for a in 0u8..=127 {
        for b in 0u8..=127 {
            cases.push(String::from_utf8(vec![a, b]).unwrap());
        }
    }
    let expected: Vec<bool> = cases
        .iter()
        .map(|s| super::provider_generated::provider_kind(s))
        .collect();
    assert_eq!(
        expected,
        crate::test_lean::evaluate_operation::<_, Vec<bool>>("journal", "provider-eval", &cases)
    );
}

#[test]
fn no_login_is_trusted_until_one_is_configured() {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        "tailscale-user-login",
        "commander@fixture.test".parse().unwrap(),
    );
    let none = axum::http::HeaderMap::new();
    assert!(!super::server::identified(None, &headers));
    assert!(super::server::identified(
        Some("commander@fixture.test"),
        &headers
    ));
    assert!(!super::server::identified(
        Some("commander@fixture.test"),
        &none
    ));
}

#[test]
fn the_socket_table_names_one_owner_for_an_exact_loopback_connection() {
    let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:12D1 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1007        0 1 1\n   1: 0100007F:C350 0100007F:12D1 01 00000000:00000000 00:00000000 00000000     0        0 2 1\n   2: 0100007F:C351 0100007F:12D1 01 00000000:00000000 00:00000000 00000000  1008        0 3 1\n";
    let at = |port: u16| std::net::SocketAddr::from(([127, 0, 0, 1], port));
    assert_eq!(super::server::owner(table, at(50000), at(4817)), Some(0));
    assert_eq!(super::server::owner(table, at(50001), at(4817)), Some(1008));
    assert_eq!(super::server::owner(table, at(50002), at(4817)), None);
    assert_eq!(super::server::owner(table, at(50000), at(4818)), None);
    let twice = format!("{table}   3: 0100007F:C350 0100007F:12D1 01 0:0 00:0 0 1008 0 4 1\n");
    assert_eq!(super::server::owner(&twice, at(50000), at(4817)), None);
    let v6: std::net::SocketAddr = "[::1]:50000".parse().unwrap();
    assert_eq!(super::server::owner(table, v6, at(4817)), None);
}

#[test]
fn generated_freshness_matches_lean() {
    let cases: Vec<(u64, u64)> = [0, 1, 599, 600, 601]
        .into_iter()
        .flat_map(|age| [1, 600].map(|valid| (age, valid)))
        .collect();
    let inputs: Vec<_> = cases
        .iter()
        .map(|(age, valid)| json!({"age":age,"valid":valid}))
        .collect();
    assert_eq!(
        cases
            .iter()
            .map(|(age, valid)| generated::fresh(*age, *valid))
            .collect::<Vec<_>>(),
        crate::test_lean::evaluate_operation::<_, Vec<bool>>(
            "journal",
            "workspace-fresh-eval",
            &inputs
        )
    );
}

#[test]
fn a_reading_is_shown_as_reported_only_while_its_last_report_is_recent_and_readable() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE workspace_sessions(id TEXT PRIMARY KEY); INSERT INTO workspace_sessions VALUES ('w');")
        .unwrap();
    db.execute_batch(include_str!("readings.sql")).unwrap();
    for (subject, observed, valid) in [
        (
            "recent",
            "strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 seconds')",
            2,
        ),
        (
            "just late",
            "strftime('%Y-%m-%dT%H:%M:%fZ','now','-2.4 seconds')",
            2,
        ),
        (
            "ahead",
            "strftime('%Y-%m-%dT%H:%M:%fZ','now','+1 hours')",
            2,
        ),
        ("unreadable", "'not a time'", 600),
    ] {
        db.execute(
            &format!("INSERT INTO workspace_readings VALUES ('w',?1,'ok','','2026-01-01T00:00:00Z',{observed},?2)"),
            rusqlite::params![subject, valid],
        )
        .unwrap();
    }
    let shown: Vec<_> = super::readings::all(&db)
        .unwrap()
        .into_iter()
        .map(|c| (c.subject, c.level, c.stale))
        .collect();
    use super::types::Level::{Ok, Unknown};
    assert_eq!(
        shown,
        [
            ("ahead".to_string(), Unknown, true),
            ("just late".to_string(), Unknown, true),
            ("recent".to_string(), Ok, false),
            ("unreadable".to_string(), Unknown, true)
        ]
    );
}
