#[path = "runner_output_tests.rs"]
mod runner_output;

#[test]
fn the_socket_table_names_one_owner_for_an_exact_loopback_connection() {
    let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:12D1 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1007        0 1 1\n   1: 0100007F:C350 0100007F:12D1 01 00000000:00000000 00:00000000 00000000     0        0 2 1\n   2: 0100007F:C351 0100007F:12D1 01 00000000:00000000 00:00000000 00000000  1008        0 3 1\n";
    let at = |port: u16| std::net::SocketAddr::from(([127, 0, 0, 1], port));
    assert_eq!(
        super::server::identity::owner(table, at(50000), at(4817)),
        Some(0)
    );
    assert_eq!(
        super::server::identity::owner(table, at(50001), at(4817)),
        Some(1008)
    );
    assert_eq!(
        super::server::identity::owner(table, at(50002), at(4817)),
        None
    );
    assert_eq!(
        super::server::identity::owner(table, at(50000), at(4818)),
        None
    );
    let twice = format!("{table}   3: 0100007F:C350 0100007F:12D1 01 0:0 00:0 0 1008 0 4 1\n");
    assert_eq!(
        super::server::identity::owner(&twice, at(50000), at(4817)),
        None
    );
    let v6: std::net::SocketAddr = "[::1]:50000".parse().unwrap();
    assert_eq!(super::server::identity::owner(table, v6, at(4817)), None);
}

#[test]
fn the_socket_table_counts_sockets_by_inode_and_never_an_unowned_row() {
    let head = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n";
    let row = |sl: u8, uid: u32, inode: u32| {
        format!(
            "   {sl}: 0100007F:C350 0100007F:12D1 01 00000000:00000000 00:00000000 00000000  {uid}        0 {inode} 1 0000000000000000 20 4 30 10 -1\n"
        )
    };
    let owner = |rows: &[String]| {
        let at = |port: u16| std::net::SocketAddr::from(([127, 0, 0, 1], port));
        super::server::identity::owner(&format!("{head}{}", rows.concat()), at(50000), at(4817))
    };
    assert_eq!(owner(&[row(0, 1008, 7), row(1, 1008, 7)]), Some(1008));
    assert_eq!(owner(&[row(0, 1008, 7), row(1, 1008, 8)]), None);
    assert_eq!(owner(&[row(0, 1008, 0)]), None);
    assert_eq!(owner(&[row(0, 0, 0), row(1, 1008, 7)]), Some(1008));
    assert_eq!(owner(&[row(0, 1008, 7), row(1, 1009, 7)]), None);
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

#[test]
fn a_check_summary_loses_characters_that_hide_or_reorder_text() {
    let output = "\n pro\u{2028}bi\u{202e}ng\u{200b} now\u{2029}\nsecond\n";
    assert_eq!(super::watch::summary(output.as_bytes()), "probing now");
}

#[test]
fn a_tasks_numbered_requirements_are_its_conditions_and_a_task_without_any_is_one_condition_titled_as_it_is()
 {
    use super::board::row::conditions_of;
    assert_eq!(
        conditions_of(
            "Title",
            "Read first.\n1. One\n   continued here\n  2. Two\n10. Ten"
        ),
        ["One continued here", "Two", "Ten"]
    );
    assert_eq!(conditions_of("Title", "No numbered line."), ["Title"]);
    assert_eq!(conditions_of("Title", "1.not a condition"), ["Title"]);
}

#[test]
fn a_lookup_that_could_not_be_made_is_not_a_completed_negative() {
    use super::generated::Source;
    use super::server::identity::{proxy, source};
    use std::io::{Error, ErrorKind};
    let at = |port| std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let read = |kind: ErrorKind| proxy(Err(Error::from(kind)), at(50000), at(4817), 0).0;
    assert!(!read(ErrorKind::PermissionDenied));
    assert!(!read(ErrorKind::Other));
    assert!(read(ErrorKind::NotFound));
    let rows = |uids: &[u32]| {
        let row = |(n, uid): (usize, &u32)| {
            format!(
                "{n}: 0100007F:C350 0100007F:12D1 01 0:0 00:0 0 {uid} 0 {} 1\n",
                n + 7
            )
        };
        let table = uids.iter().enumerate().map(row).collect();
        proxy(Ok(table), at(50000), at(4817), 0)
    };
    assert_eq!(rows(&[0]), (true, true));
    assert_eq!(rows(&[1008]), (true, false), "another user is refused");
    assert_eq!(rows(&[]), (false, false), "a missing row proves nothing");
    assert_eq!(rows(&[0, 1008]), (false, false), "nor do two sockets");
    let v6 = "[::1]:50000".parse().unwrap();
    assert_eq!(proxy(Ok(String::new()), v6, at(4817), 0), (true, false));
    let bound = |ip: &str, kind: ErrorKind| source(&[ip.into()], |_| Err(Error::from(kind)));
    assert_eq!(bound("100.64.0.1", ErrorKind::Other), Source::Untold);
    assert_eq!(
        bound("100.64.0.1", ErrorKind::AddrNotAvailable),
        Source::Elsewhere
    );
    assert_eq!(
        bound("192.0.2.1", ErrorKind::AddrNotAvailable),
        Source::Unknown
    );
    assert_eq!(bound("192.0.2.1", ErrorKind::Other), Source::Unknown);
}
