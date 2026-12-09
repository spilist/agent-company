use super::super::{
    history, import, read, select,
    snapshot::Snapshot,
    test_support::{counts, message},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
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
    let mut records = vec![json!({"type": "session_meta", "ordinal": start,
        "payload": {"id": SESSION, "history_mode": "paginated", "history_base": base}})];
    for (index, event) in events.iter().enumerate() {
        let mut event = event.clone();
        event["ordinal"] = json!(start + u64::try_from(index).unwrap() + 1);
        records.push(event);
    }
    write_records(&path, &records);
    path
}

fn write_records(path: &Path, records: &[Value]) {
    fs::write(
        path,
        records
            .iter()
            .map(|record| format!("{record}\n"))
            .collect::<String>(),
    )
    .unwrap();
}

fn ids(store: &Path) -> Vec<String> {
    read(store, SESSION, None)
        .unwrap()
        .entries
        .into_iter()
        .map(|entry| entry.event.id)
        .collect()
}

#[test]
fn nested_edits_preserve_original_evidence_and_migrate_an_existing_archive() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let root = rollout(
        directory.path(),
        1,
        None,
        &[
            message(1, "user", "retained request"),
            message(2, "assistant", "retained answer"),
            message(3, "user", "original request"),
            message(4, "assistant", "answer before edit"),
        ],
    );
    let original = fs::read(&root).unwrap();
    import("codex", &store, std::slice::from_ref(&root)).unwrap();
    let original_event =
        serde_json::to_value(&read(&store, SESSION, None).unwrap().entries[2].event).unwrap();
    Connection::open(store.join("conversations.sqlite3")).unwrap().execute_batch(
        "DROP INDEX occurrence_exact_source; DROP TABLE conversation_selection; DROP TABLE conversation_heads; PRAGMA user_version = 1;"
    ).unwrap();
    assert_eq!(read(&store, SESSION, None).unwrap().view, "archive");
    let first = rollout(
        directory.path(),
        2,
        Some((&root, 3)),
        &[
            message(5, "user", "edited request"),
            message(6, "assistant", "answer after edit"),
        ],
    );
    let selected = select("codex", &store, None, &[first.clone(), root.clone()]).unwrap();
    assert_eq!(
        ids(&store),
        ["message-1", "message-2", "message-5", "message-6"]
    );
    assert_eq!(read(&store, SESSION, None).unwrap().view, "selected");
    assert!(
        read(&store, SESSION, Some("message-3"))
            .unwrap_err()
            .to_string()
            .contains("history")
    );
    let old = history(&store, SESSION, Some("message-3")).unwrap();
    let entry = old
        .entries
        .iter()
        .find(|entry| entry.event.id == "message-3")
        .unwrap();
    assert_eq!(serde_json::to_value(&entry.event).unwrap(), original_event);
    assert_eq!(entry.selected, Some(false));
    assert_eq!(fs::read(&root).unwrap(), original);
    import("codex", &store, std::slice::from_ref(&root)).unwrap();
    assert_eq!(
        read(&store, SESSION, None).unwrap().head.as_deref(),
        Some(selected.head.as_str())
    );
    let second = rollout(
        directory.path(),
        3,
        Some((&first, 1)),
        &[
            message(7, "user", "edited again"),
            message(8, "assistant", "answer after second edit"),
        ],
    );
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
    let child = rollout(
        directory.path(),
        2,
        Some((&root, 2)),
        &[message(2, "user", "new")],
    );
    let source: Vec<Value> = fs::read_to_string(&child)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let reject = |paths: &[PathBuf], expected: &str| {
        let error = select("codex", &store, Some(&selected.head), paths)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
        assert_eq!(counts(&store), before);
        assert_eq!(
            read(&store, SESSION, None).unwrap().head.as_deref(),
            Some(selected.head.as_str())
        );
    };
    reject(std::slice::from_ref(&child), "missing ancestor");
    let duplicate_directory = directory.path().join("copy");
    fs::create_dir(&duplicate_directory).unwrap();
    let duplicate = duplicate_directory.join(root.file_name().unwrap());
    fs::copy(&root, &duplicate).unwrap();
    reject(&[child.clone(), root.clone(), duplicate], "ambiguous");
    for (field, value, expected) in [
        ("end_byte_offset", json!(1), "inconsistent ordinal and byte"),
        (
            "thread_id",
            json!("00000000-0000-0000-0000-000000000002"),
            "cycle",
        ),
    ] {
        let mut records = source.clone();
        records[0]["payload"]["history_base"][field] = value;
        write_records(&child, &records);
        reject(&[child.clone(), root.clone()], expected);
    }
    let mut records = source.clone();
    records[0]["payload"]["history_base"]["end_ordinal_exclusive"] = json!(100);
    records[0]["ordinal"] = json!(100);
    records[1]["ordinal"] = json!(101);
    write_records(&child, &records);
    reject(&[child.clone(), root.clone()], "out-of-range");
    let mut records = source.clone();
    records[1]["ordinal"] = json!(99);
    write_records(&child, &records);
    reject(&[child.clone(), root.clone()], "discontinuous");
    write_records(&child, &source);
    let error = select("codex", &store, Some("stale"), &[child, root])
        .unwrap_err()
        .to_string();
    assert!(error.contains("head changed"));
    assert_eq!(counts(&store), before);
}

#[test]
fn competing_selections_accept_one_head_and_roll_back_the_losing_import() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let root = rollout(
        directory.path(),
        1,
        None,
        &[message(1, "user", "before edit")],
    );
    let initial = select("codex", &store, None, std::slice::from_ref(&root)).unwrap();
    let left = rollout(
        directory.path(),
        2,
        Some((&root, 1)),
        &[message(2, "user", "left")],
    );
    let right = rollout(
        directory.path(),
        3,
        Some((&root, 1)),
        &[message(3, "user", "right")],
    );
    let barrier = Arc::new(Barrier::new(2));
    let workers: Vec<_> = [left, right]
        .into_iter()
        .map(|leaf| {
            let (store, root, expected, barrier) = (
                store.clone(),
                root.clone(),
                initial.head.clone(),
                barrier.clone(),
            );
            std::thread::spawn(move || {
                barrier.wait();
                select("codex", &store, Some(&expected), &[leaf, root])
                    .map_err(|error| error.to_string())
            })
        })
        .collect();
    let results: Vec<_> = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(
        results
            .iter()
            .filter_map(|result| result.as_ref().err())
            .all(|error| error.contains("head changed"))
    );
    assert_eq!(read(&store, SESSION, None).unwrap().total_events, 1);
    assert_eq!(history(&store, SESSION, None).unwrap().total_events, 2);
    assert_eq!(counts(&store), (2, 2, 2));
}

#[test]
fn selection_reports_an_unfinished_tail_and_includes_it_only_after_completion() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let root = rollout(directory.path(), 1, None, &[]);
    let mut next = message(1, "user", "completed later");
    next["ordinal"] = json!(1);
    fs::OpenOptions::new()
        .append(true)
        .open(&root)
        .unwrap()
        .write_all(next.to_string().as_bytes())
        .unwrap();
    let first = select("codex", &store, None, std::slice::from_ref(&root)).unwrap();
    assert!(first.imports[0].deferred_bytes > 0);
    assert!(read(&store, SESSION, None).unwrap().entries.is_empty());
    fs::OpenOptions::new()
        .append(true)
        .open(&root)
        .unwrap()
        .write_all(b"\n")
        .unwrap();
    select("codex", &store, Some(&first.head), &[root]).unwrap();
    assert_eq!(ids(&store), ["message-1"]);
}
