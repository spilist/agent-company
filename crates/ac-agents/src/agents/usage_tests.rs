use super::*;
use serde_json::json;
use std::fs;

#[test]
fn pi_discovery_accepts_no_sessions_and_reads_only_the_header() {
    let home = tempfile::tempdir().unwrap();
    let mut sessions = Sessions::new();
    pi(&mut sessions, home.path()).unwrap();

    let folder = home.path().join(".pi/agent/sessions/project");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("one.jsonl");
    let header = json!({"type":"session","id":"one"}).to_string();
    let mut bytes = header.into_bytes();
    bytes.push(b'\n');
    bytes.extend(std::iter::repeat_n(b'x', 2 * 1024 * 1024));
    fs::write(&path, bytes).unwrap();
    sessions.insert(("pi".into(), "one".into()), Session::default());
    pi(&mut sessions, home.path()).unwrap();
    assert_eq!(sessions[&("pi".into(), "one".into())].path, Some(path));
}

#[test]
fn pi_parent_and_child_usage_keep_distinct_identities() {
    let parent = json!({
        "id": "event-parent",
        "type": "message",
        "message": {
            "role": "assistant",
            "provider": "opengateway",
            "model": "deepseek/deepseek-v4.1-flash-eco",
            "responseId": "response-parent",
            "usage": {"input": 10, "cacheRead": 4, "cacheWrite": 2, "output": 3}
        }
    });
    match record("pi", "session", &parent).unwrap() {
        Record::Message {
            key,
            model,
            provider,
            counts,
            ..
        } => {
            assert_eq!(key, "response-parent");
            assert_eq!(provider, "opengateway");
            assert_eq!(model, "deepseek/deepseek-v4.1-flash-eco");
            assert_eq!(counts, [Some(10), Some(4), Some(2), Some(3)]);
        }
        _ => panic!("parent usage was not a message"),
    }
    let child = json!({
        "id": "event-tool",
        "type": "message",
        "message": {
            "role": "toolResult",
            "toolName": "subagent",
            "toolCallId": "call-review",
            "details": {"results": [{
                "agent": "reviewer",
                "step": 1,
                "status": "completed",
                "usageComplete": true,
                "provider": "opengateway",
                "model": "deepseek/deepseek-v4.1-flash-eco",
                "usage": {"input": 7, "cacheRead": 5, "cacheWrite": 1, "output": 6, "turns": 1},
                "usageEvents": [{"id": "response-child", "at": 123, "provider": "opengateway", "model": "deepseek/deepseek-v4.1-flash-eco", "input": 7, "cacheRead": 5, "cacheWrite": 1, "output": 6}]
            }]}
        }
    });
    match record("pi", "session", &child).unwrap() {
        Record::Messages { rows, gap, .. } => {
            assert!(!gap);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].0, "call-review:1:0:response-child");
            assert_eq!(rows[0].1, "deepseek/deepseek-v4.1-flash-eco");
            assert_eq!(rows[0].3, [Some(7), Some(5), Some(1), Some(6)]);
            assert_eq!(rows[0].4, Some(123));
        }
        _ => panic!("child usage was not a batch"),
    }
}

#[test]
fn pi_tool_result_without_usage_is_a_gap() {
    let child = json!({"type":"message","id":"e","message":{"role":"toolResult","toolName":"subagent","details":{}}});
    assert!(matches!(
        record("pi", "session", &child).unwrap(),
        Record::Gap
    ));
}

#[test]
fn pi_interrupted_child_keeps_valid_siblings_and_marks_a_gap() {
    let child = json!({
        "type":"message",
        "id":"e",
        "message":{
            "role":"toolResult",
            "toolName":"subagent",
            "toolCallId":"call-review",
            "details":{"results":[
                {"status":"completed","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","step":1,"usageComplete":true,
                 "usage":{"input":7,"cacheRead":0,"cacheWrite":0,"output":1,"turns":1},
                 "usageEvents":[{"id":"one","at":100,"provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","input":7,"cacheRead":0,"cacheWrite":0,"output":1}]},
                {"status":"aborted","provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","step":2,"usageComplete":true,
                 "usage":{"input":3,"cacheRead":0,"cacheWrite":0,"output":1,"turns":1},
                 "usageEvents":[{"id":"two","at":200,"provider":"opengateway","model":"deepseek/deepseek-v4.1-flash-eco","input":3,"cacheRead":0,"cacheWrite":0,"output":1}]}
            ]}
        }
    });
    match record("pi", "session", &child).unwrap() {
        Record::Messages { rows, gap, .. } => {
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].4, Some(100));
            assert_eq!(rows[1].4, Some(200));
            assert!(gap);
        }
        _ => panic!("interrupted child did not preserve its usage"),
    }
}
#[test]
fn completed_pi_child_with_a_missing_counter_is_incomplete() {
    let child = json!({
        "id": "event-tool",
        "type": "message",
        "message": {
            "role": "toolResult",
            "toolName": "subagent",
            "toolCallId": "call-partial",
            "details": {"results": [{
                "provider": "opengateway",
                "model": "deepseek/deepseek-v4.1-flash-eco",
                "status": "completed",
                "usage": {"input": 10}
            }]}
        }
    });
    assert!(matches!(
        record("pi", "session", &child).unwrap(),
        Record::Gap
    ));
}

#[test]
fn persisted_assistant_subagent_call_opens_coverage_until_its_result() {
    let parent = json!({
        "id": "event-parent",
        "type": "message",
        "message": {
            "role": "assistant",
            "provider": "opengateway",
            "model": "deepseek/deepseek-v4.1-flash-eco",
            "responseId": "response-parent",
            "usage": {"input": 10, "cacheRead": 4, "cacheWrite": 2, "output": 3},
            "content": [{"type": "toolCall", "id": "call-persisted", "name": "subagent"}]
        }
    });
    match record("pi", "session", &parent).unwrap() {
        Record::Message { opens, .. } => {
            assert_eq!(opens.len(), 1);
            assert_eq!(opens[0].0, "call-persisted");
            assert!(opens[0].1.is_none());
        }
        _ => panic!("assistant subagent call was not retained"),
    }
}

#[test]
fn pi_auxiliary_usage_is_attributed_and_unsupported_usage_is_a_gap() {
    let warm = json!({
        "id": "warm-one",
        "type": "usage",
        "kind": "cache_warm",
        "provider": "opengateway",
        "model": "deepseek/deepseek-v4.1-flash-eco",
        "usage": {"input": 12, "cacheRead": 3, "cacheWrite": 4, "output": 2}
    });
    match record("pi", "session", &warm).unwrap() {
        Record::Message {
            key,
            provider,
            counts,
            ..
        } => {
            assert_eq!(key, "auxiliary:warm-one");
            assert_eq!(provider, "opengateway");
            assert_eq!(counts, [Some(12), Some(3), Some(4), Some(2)]);
        }
        _ => panic!("persisted Pi auxiliary usage was skipped"),
    }
    let unattributed = json!({
        "id": "compact-one",
        "type": "compaction",
        "usage": {"input": 100, "cacheRead": 0, "cacheWrite": 0, "output": 20}
    });
    assert!(matches!(
        record("pi", "session", &unattributed).unwrap(),
        Record::Gap
    ));
    let future = json!({
        "id": "future-one",
        "type": "future_usage",
        "usage": {"input": 1}
    });
    assert!(matches!(
        record("pi", "session", &future).unwrap(),
        Record::Gap
    ));
}

#[test]
fn codex_paths_batches_lookups_across_sessions() {
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE threads(id TEXT PRIMARY KEY, rollout_path TEXT);")
        .unwrap();
    for i in 0..550 {
        let id = format!("sess-{i}");
        let path = format!("/tmp/rollout-{i}.jsonl");
        db.execute("INSERT INTO threads VALUES(?, ?)", [&id, &path])
            .unwrap();
    }

    let mut empty = Sessions::new();
    assert_eq!(codex_paths(&db, &mut empty).unwrap(), 0);

    let mut mixed_only = Sessions::new();
    mixed_only.insert(("claude".into(), "c1".into()), Session::default());
    mixed_only.insert(("pi".into(), "p1".into()), Session::default());
    assert_eq!(codex_paths(&db, &mut mixed_only).unwrap(), 0);

    let mut boundary = Sessions::new();
    for i in 0..500 {
        boundary.insert(("codex".into(), format!("sess-{i}")), Session::default());
    }
    boundary.insert(("claude".into(), "c1".into()), Session::default());
    assert_eq!(codex_paths(&db, &mut boundary).unwrap(), 1);
    for i in 0..500 {
        assert_eq!(
            boundary[&("codex".into(), format!("sess-{i}"))].path,
            Some(std::path::PathBuf::from(format!("/tmp/rollout-{i}.jsonl")))
        );
    }
    assert_eq!(boundary[&("claude".into(), "c1".into())].path, None);

    let mut sessions = Sessions::new();
    for i in 0..550 {
        sessions.insert(("codex".into(), format!("sess-{i}")), Session::default());
    }
    sessions.insert(("codex".into(), "missing".into()), Session::default());
    sessions.insert(("pi".into(), "p1".into()), Session::default());
    assert_eq!(codex_paths(&db, &mut sessions).unwrap(), 2);
    for i in 0..550 {
        assert_eq!(
            sessions[&("codex".into(), format!("sess-{i}"))].path,
            Some(std::path::PathBuf::from(format!("/tmp/rollout-{i}.jsonl")))
        );
    }
    assert_eq!(sessions[&("codex".into(), "missing".into())].path, None);
    assert_eq!(sessions[&("pi".into(), "p1".into())].path, None);
}

#[test]
fn pi_discovery_skips_re_parsing_known_unchanged_session_headers() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".pi/agent/sessions/project");
    std::fs::create_dir_all(&folder).unwrap();

    let cached_path = folder.join("cached.jsonl");
    std::fs::write(&cached_path, "not valid json\n").unwrap();
    let meta = std::fs::symlink_metadata(&cached_path).unwrap();
    let known = KnownFile {
        path: cached_path.clone(),
        fingerprint: FileFingerprint::from_metadata(&meta).unwrap(),
    };

    let fresh_path = folder.join("fresh.jsonl");
    std::fs::write(
        &fresh_path,
        format!("{}\n", json!({"type":"session","id":"fresh"})),
    )
    .unwrap();

    let mut sessions = Sessions::new();
    sessions.insert(
        ("pi".into(), "cached".into()),
        Session {
            known: Some(known.clone()),
            ..Session::default()
        },
    );
    pi(&mut sessions, home.path()).unwrap();
    assert_eq!(
        sessions[&("pi".into(), "cached".into())].path,
        Some(cached_path.clone())
    );

    sessions.insert(("pi".into(), "fresh".into()), Session::default());
    pi(&mut sessions, home.path()).unwrap();
    assert_eq!(
        sessions[&("pi".into(), "cached".into())].path,
        Some(cached_path)
    );
    assert_eq!(
        sessions[&("pi".into(), "fresh".into())].path,
        Some(fresh_path)
    );
}

#[test]
fn pi_discovery_rejects_outside_root_symlink_and_atomic_inode_replacement() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".pi/agent/sessions/project");
    std::fs::create_dir_all(&folder).unwrap();

    let outside_path = home.path().join("outside.jsonl");
    std::fs::write(&outside_path, "not valid json\n").unwrap();
    let outside_meta = std::fs::symlink_metadata(&outside_path).unwrap();
    let outside_known = KnownFile {
        path: outside_path,
        fingerprint: FileFingerprint::from_metadata(&outside_meta).unwrap(),
    };
    let mut sessions = Sessions::new();
    sessions.insert(
        ("pi".into(), "escaped".into()),
        Session {
            known: Some(outside_known),
            ..Session::default()
        },
    );
    pi(&mut sessions, home.path()).unwrap();
    assert_eq!(sessions[&("pi".into(), "escaped".into())].path, None);

    #[cfg(unix)]
    {
        let target = folder.join("target.jsonl");
        std::fs::write(&target, "not valid json\n").unwrap();
        let sym = folder.join("sym.jsonl");
        std::os::unix::fs::symlink(&target, &sym).unwrap();
        let target_meta = std::fs::symlink_metadata(&target).unwrap();
        let mut sym_sessions = Sessions::new();
        sym_sessions.insert(
            ("pi".into(), "sym".into()),
            Session {
                known: Some(KnownFile {
                    path: sym,
                    fingerprint: FileFingerprint::from_metadata(&target_meta).unwrap(),
                }),
                ..Session::default()
            },
        );
        pi(&mut sym_sessions, home.path()).unwrap();
        assert_eq!(sym_sessions[&("pi".into(), "sym".into())].path, None);

        let atom_path = folder.join("atom.jsonl");
        let original = format!("{}\n", json!({"type":"session","id":"cached"}));
        let replacement = format!("{}\n", json!({"type":"session","id":"other1"}));
        assert_eq!(original.len(), replacement.len());
        std::fs::write(&atom_path, &original).unwrap();
        let orig_meta = std::fs::symlink_metadata(&atom_path).unwrap();
        let orig_mtime = orig_meta.modified().unwrap();
        let orig_known = KnownFile {
            path: atom_path.clone(),
            fingerprint: FileFingerprint::from_metadata(&orig_meta).unwrap(),
        };

        let tmp_path = folder.join("atom.tmp");
        std::fs::write(&tmp_path, &replacement).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&tmp_path)
            .unwrap()
            .set_modified(orig_mtime)
            .unwrap();
        std::fs::rename(&tmp_path, &atom_path).unwrap();
        let new_meta = std::fs::symlink_metadata(&atom_path).unwrap();
        assert_eq!(new_meta.len(), orig_meta.len());
        assert_eq!(file_mtime_ns(&new_meta), file_mtime_ns(&orig_meta));
        assert_ne!(file_identity(&new_meta), file_identity(&orig_meta));

        let mut atom_sessions = Sessions::new();
        atom_sessions.insert(
            ("pi".into(), "cached".into()),
            Session {
                known: Some(orig_known),
                ..Session::default()
            },
        );
        atom_sessions.insert(("pi".into(), "other1".into()), Session::default());
        pi(&mut atom_sessions, home.path()).unwrap();
        assert_eq!(atom_sessions[&("pi".into(), "cached".into())].path, None);
        assert_eq!(
            atom_sessions[&("pi".into(), "other1".into())].path,
            Some(atom_path)
        );
    }
}

#[cfg(unix)]
#[test]
fn pi_discovery_rejects_unreadable_known_session_until_permissions_are_restored() {
    use std::os::unix::fs::PermissionsExt;

    if rustix::process::geteuid().as_raw() == 0 {
        return;
    }

    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join(".pi/agent/sessions/project");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("perm.jsonl");
    std::fs::write(
        &path,
        format!("{}\n", json!({"type":"session","id":"perm"})),
    )
    .unwrap();
    let orig_meta = std::fs::symlink_metadata(&path).unwrap();
    let known = KnownFile {
        path: path.clone(),
        fingerprint: FileFingerprint::from_metadata(&orig_meta).unwrap(),
    };

    let mut sessions = Sessions::new();
    sessions.insert(
        ("pi".into(), "perm".into()),
        Session {
            known: Some(known.clone()),
            ..Session::default()
        },
    );
    pi(&mut sessions, home.path()).unwrap();
    assert_eq!(
        sessions[&("pi".into(), "perm".into())].path,
        Some(path.clone())
    );

    struct Restore(std::path::PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o644));
        }
    }
    let _guard = Restore(path.clone());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let locked_meta = std::fs::symlink_metadata(&path).unwrap();
    assert_eq!(
        FileFingerprint::from_metadata(&locked_meta),
        Some(known.fingerprint.clone())
    );

    let mut blocked = Sessions::new();
    blocked.insert(
        ("pi".into(), "perm".into()),
        Session {
            known: Some(known.clone()),
            ..Session::default()
        },
    );
    assert!(pi(&mut blocked, home.path()).is_err());
    assert_eq!(blocked[&("pi".into(), "perm".into())].path, None);

    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    let mut restored = Sessions::new();
    restored.insert(
        ("pi".into(), "perm".into()),
        Session {
            known: Some(known),
            ..Session::default()
        },
    );
    pi(&mut restored, home.path()).unwrap();
    assert_eq!(restored[&("pi".into(), "perm".into())].path, Some(path));
}
