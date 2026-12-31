use super::*;
use crate::storage;

fn oid(n: u8) -> String {
    format!("{n:040x}")
}
fn digest(value: &str) -> String {
    value.chars().next().unwrap_or('0').to_string().repeat(64)
}
fn request_text(
    task: &str,
    report: &str,
    base: &str,
    head: &str,
    pull: u64,
    internal: bool,
    discussion: &str,
) -> String {
    let observation = if internal {
        format!(
            "Internal review required after external silence. Head {head}, base {base}, empty since 10 ms UTC, scope {}",
            digest(discussion)
        )
    } else {
        format!(
            "Reviewed head: {head}, Base: {base}, review SHA256 {}, discussion SHA256 {}",
            digest("a"),
            digest(discussion)
        )
    };
    let instruction = if internal {
        "Read two independent internal reviews of this integration. For pass include their distinct references as internal_passes per docs/Landing.md for"
    } else {
        "Read the review and replies, then record pass/blocker/unknown per docs/Landing.md for"
    };
    let evidence = json!({
        "reference": format!("https://github.com/spilist/agent-company/pull/{pull}#issuecomment-1"),
        "observation": observation
    });
    format!("Main review required for {task} report {report}. {instruction} {evidence}")
}
fn setup(tasks: &[&str]) -> Board {
    let board = Board::new(tasks);
    board.register("worker-b");
    board.main("worker-b");
    for task in tasks {
        board
            .db
            .execute(
                "UPDATE workspace_threads SET session='worker-b' WHERE id=?1",
                [task],
            )
            .unwrap();
    }
    board
}
fn bindings_table(db: &rusqlite::Connection) {
    db.execute_batch(
        "CREATE TABLE landing_publication_bindings(report TEXT NOT NULL, base TEXT NOT NULL, head TEXT NOT NULL, confirmed INTEGER NOT NULL DEFAULT 0, sequence INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(report,base)) STRICT;",
    )
    .unwrap();
}
fn bind(
    db: &rusqlite::Connection,
    report: &str,
    base: &str,
    head: &str,
    confirmed: i64,
    sequence: i64,
) {
    db.execute(
        "INSERT INTO landing_publication_bindings(report,base,head,confirmed,sequence) VALUES(?1,?2,?3,?4,?5)",
        rusqlite::params![report, base, head, confirmed, sequence],
    )
    .unwrap();
}
fn request(board: &Board, work: &Work, text: &str) -> String {
    repair::review_comment(
        &board.db,
        board.app(),
        "worker-b",
        work,
        &json!({"review_request": text}),
    )
    .unwrap();
    format!("review-needed-{}", storage::digest(text.as_bytes()))
}
fn notice(board: &Board, work: &Work, key: &str, text: &str) {
    repair::notice(&board.db, work, key.to_owned(), text).unwrap();
}
fn selected(board: &Board, task: &str, session: &str) -> Vec<String> {
    let threads = crate::threads::all(&board.db).unwrap();
    let notices = notice::notices();
    let projection =
        crate::delivery::project(&board.db, None, &threads, None, true, &notices).unwrap();
    projection
        .pending
        .into_iter()
        .find(|p| p.thread == task && p.session == session)
        .map(|p| p.messages.into_iter().map(|m| m.id).collect())
        .unwrap_or_default()
}

#[test]
fn an_updated_integration_retires_only_the_old_request_and_keeps_the_report_notice() {
    let board = setup(&["ws-task", "ws-other"]);
    let work = Work {
        task: "ws-task".into(),
        report: "ws-report".into(),
        commit: oid(9),
    };
    bindings_table(&board.db);
    let (old_base, old_head) = (oid(1), oid(2));
    let (new_base, new_head) = (oid(3), oid(4));
    bind(&board.db, "ws-report", &old_base, &old_head, 1, 1);
    bind(&board.db, "ws-report", &new_base, &new_head, 1, 2);
    let old = request(
        &board,
        &work,
        &request_text(
            "ws-task",
            "ws-report",
            &old_base,
            &old_head,
            1443,
            false,
            "A",
        ),
    );
    notice(
        &board,
        &work,
        "report-notice",
        "Report task:ws-task report:ws-report",
    );
    let new = request(
        &board,
        &work,
        &request_text(
            "ws-task",
            "ws-report",
            &new_base,
            &new_head,
            1445,
            false,
            "B",
        ),
    );
    assert_eq!(
        selected(&board, "ws-task", "worker-b"),
        vec!["report-notice".to_owned(), new]
    );
    assert!(
        selected(&board, "ws-task", "worker-b")
            .iter()
            .all(|id| id != &old)
    );
    let kept: i64 = board
        .db
        .query_row(
            "SELECT COUNT(*) FROM workspace_comments WHERE id=?1",
            [&old],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(kept, 1, "the old request and its record remain in history");
}

#[test]
fn preserved_requests_cover_missing_unconfirmed_broken_and_amended_grounds() {
    let board = setup(&["ws-task"]);
    let work = Work {
        task: "ws-task".into(),
        report: "ws-report".into(),
        commit: oid(9),
    };
    bindings_table(&board.db);
    let (base_a, head_a) = (oid(1), oid(2));
    let (base_b, head_b) = (oid(3), oid(4));
    let (base_c, head_c) = (oid(5), oid(6));
    bind(&board.db, "ws-report", &base_a, &head_a, 1, 1);
    bind(&board.db, "ws-report", &base_b, &head_b, 1, 2);
    bind(&board.db, "ws-report", &base_c, &head_c, 0, 3);
    let stale = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_a, &head_a, 1443, false, "A"),
    );
    let stale_internal = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_a, &head_a, 1443, true, "I"),
    );
    let current = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_b, &head_b, 1445, false, "B"),
    );
    let missing = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &oid(7), &oid(8), 1447, false, "M"),
    );
    let unconfirmed = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_c, &head_c, 1448, false, "U"),
    );
    notice(
        &board,
        &work,
        "wait-notice",
        "Waiting task:ws-task reason:test",
    );
    let malformed = request(
        &board,
        &work,
        "Main review required for ws-task report ws-report. broken",
    );
    let wrong_thread = request(
        &board,
        &work,
        &request_text("ws-other", "ws-report", &base_a, &head_a, 1443, false, "W"),
    );
    let amended = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_a, &head_a, 1449, false, "D"),
    );
    board
        .db
        .execute(
            "INSERT INTO workspace_amendments(id,comment,body,digest,recorded_at,source) VALUES('amend-1',?1,'Corrected request',?2,'now','{}')",
            rusqlite::params![amended, digest("c")],
        )
        .unwrap();
    let ids = selected(&board, "ws-task", "worker-b");
    for kept in [
        current.as_str(),
        missing.as_str(),
        unconfirmed.as_str(),
        malformed.as_str(),
        wrong_thread.as_str(),
        amended.as_str(),
        "wait-notice",
    ] {
        assert!(
            ids.iter().any(|id| id == kept),
            "missing preserved {kept} in {ids:?}"
        );
    }
    for dropped in [stale.as_str(), stale_internal.as_str()] {
        assert!(
            !ids.iter().any(|id| id == dropped),
            "{dropped} should retire in {ids:?}"
        );
    }
}

#[test]
fn binding_sequence_follows_bind_and_late_confirmation_keeps_publish_order() {
    let board = setup(&["ws-task"]);
    let work = Work {
        task: "ws-task".into(),
        report: "ws-report".into(),
        commit: oid(9),
    };
    board
        .db
        .execute_batch(
            "CREATE TABLE landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL) STRICT;
             CREATE TABLE landing_publication_bindings(report TEXT NOT NULL, base TEXT NOT NULL, head TEXT NOT NULL, confirmed INTEGER NOT NULL DEFAULT 0, sequence INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(report,base)) STRICT;
             CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL) STRICT;",
        )
        .unwrap();
    let reset = || {
        board.db.execute(
            "INSERT OR REPLACE INTO landing_checks(report,snapshot) VALUES('ws-report','{\"publishing\":true,\"claim_version\":1}')",
            [],
        ).unwrap();
    };
    let (base_a, head_a) = (oid(1), oid(2));
    let (base_b, head_b) = (oid(3), oid(4));
    reset();
    crate::landing::checks::bind(&board.db, &work, &base_a, &head_a).unwrap();
    crate::landing::checks::confirm(&board.db, &work, &base_a, &head_a).unwrap();
    let request_a = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_a, &head_a, 1443, false, "A"),
    );
    reset();
    crate::landing::checks::bind(&board.db, &work, &base_b, &head_b).unwrap();
    crate::landing::checks::confirm(&board.db, &work, &base_b, &head_b).unwrap();
    assert!(!selected(&board, "ws-task", "worker-b").contains(&request_a));
    // A late confirmation of A must not reorder A above B.
    crate::landing::checks::confirm(&board.db, &work, &base_a, &head_a).unwrap();
    let seq_a: i64 = board
        .db
        .query_row(
            "SELECT sequence FROM landing_publication_bindings WHERE report='ws-report' AND base=?1",
            [&base_a],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(seq_a, 1, "late confirm keeps bind order");
    let request_b = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_b, &head_b, 1445, false, "B"),
    );
    let ids = selected(&board, "ws-task", "worker-b");
    assert!(ids.contains(&request_b));
    // Re-binding A after B raises A's bind order and keeps the restored A request.
    reset();
    crate::landing::checks::bind(&board.db, &work, &base_a, &head_a).unwrap();
    let request_a2 = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &base_a, &head_a, 1443, false, "C"),
    );
    let ids = selected(&board, "ws-task", "worker-b");
    assert!(ids.contains(&request_a2), "{ids:?}");
    assert!(!ids.contains(&request_b), "{ids:?}");
    assert!(
        !ids.contains(&request_a),
        "the older same-subject A request retires: {ids:?}"
    );
}

#[test]
fn an_empty_notice_provider_preserves_unproven_review_requests() {
    let board = setup(&["ws-task"]);
    let work = Work {
        task: "ws-task".into(),
        report: "ws-report".into(),
        commit: oid(9),
    };
    let old = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &oid(1), &oid(2), 1443, false, "A"),
    );
    let threads = crate::threads::all(&board.db).unwrap();
    let mut notices = notice::notices();
    notices.retired = |_| Ok(Vec::new());
    let projection =
        crate::delivery::project(&board.db, None, &threads, None, true, &notices).unwrap();
    let ids: Vec<String> = projection
        .pending
        .into_iter()
        .find(|p| p.thread == "ws-task" && p.session == "worker-b")
        .map(|p| p.messages.into_iter().map(|m| m.id).collect())
        .unwrap_or_default();
    assert!(ids.contains(&old), "{ids:?}");
}

#[test]
fn missing_sequence_column_preserves_requests_until_the_shared_prepare_migrates_it() {
    let board = setup(&["ws-task"]);
    let work = Work {
        task: "ws-task".into(),
        report: "ws-report".into(),
        commit: oid(9),
    };
    board
        .db
        .execute_batch(
            "CREATE TABLE landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL) STRICT;
             CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL) STRICT;
             CREATE TABLE landing_publication_bindings(report TEXT NOT NULL, base TEXT NOT NULL, head TEXT NOT NULL, confirmed INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(report,base)) STRICT;",
        )
        .unwrap();
    board
        .db
        .execute(
            "INSERT INTO landing_publication_bindings(report,base,head,confirmed) VALUES('ws-report',?1,?2,1),('ws-report',?3,?4,1)",
            rusqlite::params![oid(1), oid(2), oid(3), oid(4)],
        )
        .unwrap();
    let old = request(
        &board,
        &work,
        &request_text("ws-task", "ws-report", &oid(1), &oid(2), 1443, false, "A"),
    );
    assert!(selected(&board, "ws-task", "worker-b").contains(&old));
    let before = (notice::notices::<()>().sources)(&board.db).unwrap();
    crate::landing::checks::prepare(&board.db).unwrap();
    let after = (notice::notices::<()>().sources)(&board.db).unwrap();
    assert_ne!(
        before, after,
        "preparing the binding table invalidates the source stamp"
    );
    assert!(!selected(&board, "ws-task", "worker-b").contains(&old));
}
