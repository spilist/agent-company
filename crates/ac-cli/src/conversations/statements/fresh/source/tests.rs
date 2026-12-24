use super::super::super::tests::{SESSION, shape, write_rows};
use super::*;
use crate::conversations::history as read;

#[test]
fn changed_source_or_archive_head_is_not_current() {
    for change in ["source", "archive source head"] {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let log = root.join("main.jsonl");
        let first = shape("typed", "a-1", 1, "First.");
        write_rows(&log, std::slice::from_ref(&first));
        let (state, verified) = catch_up(root, "claude", log.to_str().unwrap(), SESSION);
        assert_eq!((state.import, state.error), ("imported", None));
        let verified = verified.unwrap();
        still_current(root, SESSION, &verified).unwrap();
        if change == "source" {
            write_rows(&log, &[first, shape("typed", "a-2", 2, "Second.")]);
        } else {
            let db = Connection::open(root.join("conversations.sqlite3")).unwrap();
            db.execute("UPDATE snapshots SET consumed_bytes = 0", [])
                .unwrap();
        }
        let error = still_current(root, SESSION, &verified).unwrap_err();
        assert!(
            error.starts_with(change) && error.contains("changed"),
            "{error}"
        );
    }
}

#[test]
fn a_source_that_did_not_import_whole_is_not_verified_and_keeps_what_was_archived() {
    let row = shape("typed", "a-1", 1, "Archived words.");
    let rewritten = shape("typed", "a-1", 1, "Rewritten text.");
    for (after, agent, session, reason) in [
        (
            Some(format!("{row}\n{{\"type\"")),
            "claude",
            SESSION,
            "7 deferred bytes",
        ),
        (
            Some(format!("{row}\nnot-json\n")),
            "claude",
            SESSION,
            "invalid JSON",
        ),
        (
            Some(format!("{rewritten}\n")),
            "claude",
            SESSION,
            "conflicts",
        ),
        (None, "claude", SESSION, "unavailable"),
        (
            Some(format!("{row}\n")),
            "claude",
            "other",
            "different session",
        ),
        (Some(format!("{row}\n")), "codex", SESSION, "did not match"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let log = root.join("main.jsonl");
        write_rows(&log, std::slice::from_ref(&row));
        import("claude", root, std::slice::from_ref(&log)).unwrap();
        let db = Connection::open(root.join("conversations.sqlite3")).unwrap();
        db.execute("UPDATE snapshots SET agent = ?1", [agent])
            .unwrap();
        match after {
            Some(text) => fs::write(&log, text).unwrap(),
            None => fs::rename(&log, root.join("gone")).unwrap(),
        }
        let (state, verified) = catch_up(root, "claude", log.to_str().unwrap(), session);
        let error = state.error.unwrap();
        assert!(error.contains(reason), "{error}");
        assert!(state.import == "failed" && verified.is_none(), "{reason}");
        let kept = read(root, SESSION, None).unwrap().entries;
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].event.content[0]["text"], "Archived words.");
    }
}
