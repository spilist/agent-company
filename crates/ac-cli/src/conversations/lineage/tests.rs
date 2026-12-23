use super::super::{
    history, import, read, select,
    snapshot::Snapshot,
    test_support::{counts, message},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Barrier},
};

const SESSION: &str = "00000000-0000-0000-0000-000000000001";

fn rollout(
    directory: &Path,
    id: usize,
    parent: Option<(&Path, usize)>,
    events: &[Value],
) -> PathBuf {
    let physical = format!("00000000-0000-0000-0000-{id:012}");
    let suffix = if physical == SESSION {
        SESSION.to_owned()
    } else {
        format!("{SESSION}_{physical}")
    };
    let path = directory.join(format!("rollout-2026-12-05T00-00-00-{suffix}.jsonl"));
    let base = parent.map(|(path, count)| {
        let source = Snapshot::read("codex", path).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap();
        let id = name.rsplit_once('_').map_or(SESSION, |(_, id)| id);
        json!({"thread_id": id, "end_ordinal_exclusive": source.records[count - 1].ordinal.unwrap() + 1,
            "end_byte_offset": source.records[count - 1].end})
    });
    let start = base
        .as_ref()
        .map_or(0, |base| base["end_ordinal_exclusive"].as_u64().unwrap());
    let mut records = vec![json!({"type": "session_meta",
        "payload": {"id": SESSION, "history_mode": "paginated", "history_base": base}})];
    records.extend_from_slice(events);
    for (ordinal, record) in (start..).zip(&mut records) {
        record["ordinal"] = json!(ordinal);
    }
    write_records(&path, &records);
    path
}

fn write_records(path: &Path, records: &[Value]) {
    let lines: String = records.iter().map(|record| format!("{record}\n")).collect();
    fs::write(path, lines).unwrap();
}

fn ids(store: &Path) -> Vec<String> {
    let entries = read(store, SESSION, None).unwrap().entries;
    entries.into_iter().map(|entry| entry.event.id).collect()
}

fn head(store: &Path) -> String {
    read(store, SESSION, None).unwrap().head.unwrap()
}

#[test]
fn nested_edits_preserve_original_evidence_and_migrate_an_existing_archive() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let said =
        |id: usize, text: &str| message(id, if id % 2 == 1 { "user" } else { "assistant" }, text);
    let events = [
        said(1, "retained request"),
        said(2, "retained answer"),
        said(3, "original request"),
        said(4, "answer before edit"),
    ];
    let root = rollout(directory.path(), 1, None, &events);
    let original = fs::read(&root).unwrap();
    import("codex", &store, std::slice::from_ref(&root)).unwrap();
    let original_event =
        serde_json::to_value(&read(&store, SESSION, None).unwrap().entries[2].event).unwrap();
    Connection::open(store.join("conversations.sqlite3")).unwrap().execute_batch(
        "DROP INDEX occurrence_exact_source; DROP TABLE conversation_selection; DROP TABLE conversation_heads; PRAGMA user_version = 1;"
    ).unwrap();
    assert_eq!(read(&store, SESSION, None).unwrap().view, "archive");
    let edit = [said(5, "edited request"), said(6, "answer after edit")];
    let first = rollout(directory.path(), 2, Some((&root, 3)), &edit);
    let selected = select("codex", &store, None, &[first.clone(), root.clone()]).unwrap();
    assert_eq!(
        ids(&store),
        ["message-1", "message-2", "message-5", "message-6"]
    );
    assert_eq!(read(&store, SESSION, None).unwrap().view, "selected");
    let excluded = read(&store, SESSION, Some("message-3")).unwrap_err();
    assert!(excluded.to_string().contains("history"));
    let old = history(&store, SESSION, Some("message-3")).unwrap();
    let mut entries = old.entries.iter();
    let entry = entries.find(|entry| entry.event.id == "message-3").unwrap();
    assert_eq!(serde_json::to_value(&entry.event).unwrap(), original_event);
    assert_eq!(entry.selected, Some(false));
    assert_eq!(fs::read(&root).unwrap(), original);
    import("codex", &store, std::slice::from_ref(&root)).unwrap();
    assert_eq!(head(&store), selected.head);
    let edit = [said(7, "edited again"), said(8, "answer after second edit")];
    let second = rollout(directory.path(), 3, Some((&first, 1)), &edit);
    let paths = [second, first, root];
    let next = select("codex", &store, Some(&selected.head), &paths).unwrap();
    assert_eq!(
        ids(&store),
        ["message-1", "message-2", "message-7", "message-8"]
    );
    let before = counts(&store);
    let replay = select("codex", &store, Some(&selected.head), &paths).unwrap();
    assert_eq!(replay.head, next.head);
    assert!(replay.imports.iter().all(|receipt| receipt.inserted == 0));
    assert_eq!(counts(&store), before);
    assert_eq!(history(&store, SESSION, None).unwrap().total_events, 8);
}

#[test]
fn malformed_or_incomplete_lineage_does_not_publish_a_partial_selection() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let root = rollout(directory.path(), 1, None, &[message(1, "user", "retained")]);
    let selected = select("codex", &store, None, std::slice::from_ref(&root)).unwrap();
    let before = counts(&store);
    let new = message(2, "user", "new");
    let child = rollout(directory.path(), 2, Some((&root, 2)), &[new]);
    let source: Vec<Value> = fs::read_to_string(&child)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let reject = |current: &str, paths: &[PathBuf], expected: &str| {
        let error = select("codex", &store, Some(current), paths).unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
        assert_eq!(counts(&store), before);
        assert_eq!(head(&store), selected.head);
    };
    let both = [child.clone(), root.clone()];
    reject("stale", &both, "head changed");
    reject(&selected.head, &both[..1], "missing ancestor");
    fs::create_dir(directory.path().join("copy")).unwrap();
    let duplicate = directory
        .path()
        .join("copy")
        .join(root.file_name().unwrap());
    fs::copy(&root, &duplicate).unwrap();
    let three = [child.clone(), root.clone(), duplicate];
    reject(&selected.head, &three, "ambiguous");
    let base = |field: &str| format!("/0/payload/history_base/{field}");
    let own = "00000000-0000-0000-0000-000000000002";
    for (changes, expected) in [
        (
            vec![(base("end_byte_offset"), json!(1))],
            "inconsistent ordinal and byte",
        ),
        (vec![(base("thread_id"), json!(own))], "cycle"),
        (
            vec![
                (base("end_ordinal_exclusive"), json!(100)),
                ("/0/ordinal".into(), json!(100)),
                ("/1/ordinal".into(), json!(101)),
            ],
            "out-of-range",
        ),
        (vec![("/1/ordinal".into(), json!(99))], "discontinuous"),
    ] {
        let mut records = json!(source);
        for (field, value) in changes {
            *records.pointer_mut(&field).unwrap() = value;
        }
        write_records(&child, records.as_array().unwrap());
        reject(&selected.head, &both, expected);
    }
}

#[test]
fn competing_selections_accept_one_head_and_roll_back_the_losing_import() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let before = message(1, "user", "before edit");
    let root = rollout(directory.path(), 1, None, &[before]);
    let initial = select("codex", &store, None, std::slice::from_ref(&root)).unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let workers = [2, 3].map(|id| {
        let edit = message(id, "user", "an edit");
        let paths = [
            rollout(directory.path(), id, Some((&root, 1)), &[edit]),
            root.clone(),
        ];
        let (store, expected, barrier) = (store.clone(), initial.head.clone(), barrier.clone());
        std::thread::spawn(move || {
            barrier.wait();
            select("codex", &store, Some(&expected), &paths).map_err(|error| error.to_string())
        })
    });
    let results = workers.map(|worker| worker.join().unwrap());
    let refused: Vec<_> = results
        .iter()
        .filter_map(|result| result.as_ref().err())
        .collect();
    assert!(refused.len() == 1 && refused[0].contains("head changed"));
    assert_eq!(read(&store, SESSION, None).unwrap().total_events, 1);
    assert_eq!(history(&store, SESSION, None).unwrap().total_events, 2);
    assert_eq!(counts(&store), (2, 2, 2));
}

#[test]
fn selection_reports_an_unfinished_tail_and_includes_it_only_after_completion() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let next = message(1, "user", "completed later");
    let root = rollout(directory.path(), 1, None, &[next]);
    let whole = fs::read(&root).unwrap();
    fs::write(&root, &whole[..whole.len() - 1]).unwrap();
    let first = select("codex", &store, None, std::slice::from_ref(&root)).unwrap();
    assert!(first.imports[0].deferred_bytes > 0);
    assert!(ids(&store).is_empty());
    fs::write(&root, whole).unwrap();
    select("codex", &store, Some(&first.head), &[root]).unwrap();
    assert_eq!(ids(&store), ["message-1"]);
}
