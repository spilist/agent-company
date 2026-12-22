use super::*;
use crate::{storage, workspace::store};
use serde_json::json;

fn page(view: &Value) -> Ready {
    Ready::by_content("stamp".into(), "reader", view.clone()).unwrap()
}

fn body(ready: &Ready) -> Value {
    serde_json::from_slice(&ready.raw().unwrap()).unwrap()
}

#[test]
fn every_field_of_the_page_answer_except_the_statistics_changes_the_tag()
-> crate::workspace::Result<()> {
    let root = tempfile::tempdir()?;
    if std::env::var_os("AC_SNAPSHOT_FIXTURE").is_none() {
        let test = std::thread::current();
        let child = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", test.name().unwrap(), "--nocapture"])
            .env("AC_SNAPSHOT_FIXTURE", "1")
            .env("AC_REPOSITORIES", root.path().join("repositories.json"))
            .env("AC_SLOTS", root.path().join("slots"))
            .output()?;
        assert!(
            child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed"),
            "{child:?}"
        );
        return Ok(());
    }
    store::initialize(root.path())?;
    let db = storage::database(&root.path().join("journal.sqlite3"))?;
    let revision = db.query_row("PRAGMA data_version", [], |row| row.get(0))?;
    let selection = store::Selection {
        session: None,
        viewer: Some("commander"),
        task: None,
        kind: store::SnapshotKind::Full,
        screen: None,
        detail: false,
    };
    let (_, shown) =
        store::conditional_snapshot(root.path(), selection, "board", Some(revision), |_| false)?;
    let mut view = serde_json::to_value(shown.unwrap())?;
    for name in ["files", "overlord", "panes", "scope", "read_publications"] {
        view[name] = json!("shown");
    }
    let before = page(&view);
    let names: Vec<_> = view.as_object().unwrap().keys().cloned().collect();
    assert!(names.len() > 30 && names.iter().any(|name| name == "stats"));
    for name in names {
        let mut changed = view.clone();
        changed[&name] = json!({"changed": true});
        let after = page(&changed);
        assert_eq!(body(&after)[&name], changed[&name], "{name} is not sent");
        assert_eq!(after.tag == before.tag, name == "stats", "{name}");
    }
    Ok(())
}

#[test]
fn a_repeated_report_and_the_clock_change_neither_the_answer_nor_its_tag() {
    let at = |time: &str, count: u64, stale: bool| {
        json!({
            "conditions": [
                {"subject": "build", "stale": false, "observed_at": time, "report_sequence": count},
                {"subject": "gone", "stale": true, "observed_at": "then", "report_sequence": 1},
                {"subject": "late", "stale": stale, "observed_at": "earlier", "report_sequence": 2},
            ],
            "home": {"goals": [{"mission": "goal", "check": {"at": "then", "age_seconds": count}}, {}]},
            "idle_offer": {"observed_at": time, "goals": [{"goal": "goal", "idle_seconds": count}], "held": []},
            "journal": {"observed_at": time, "store": "atlas"},
            "stats": {"waits": count},
        })
    };
    let (first, second) = (page(&at("one", 1, false)), page(&at("two", 2, false)));
    assert_eq!(first.tag, second.tag);
    let mut shown = body(&second);
    assert_eq!(shown["stats"].take(), json!({"waits": 2}));
    assert_eq!(
        shown,
        json!({
            "conditions": [
                {"subject": "build", "stale": false},
                {"subject": "gone", "stale": true, "observed_at": "then"},
                {"subject": "late", "stale": false},
            ],
            "home": {"goals": [{"mission": "goal", "check": {"at": "then"}}, {}]},
            "idle_offer": {"goals": [{"goal": "goal"}], "held": []},
            "journal": {"store": "atlas"},
            "stats": null,
        })
    );
    let stale = page(&at("one", 1, true));
    assert_ne!(stale.tag, first.tag);
    assert_eq!(body(&stale)["conditions"][2]["observed_at"], "earlier");
}

#[test]
fn the_same_content_packs_to_the_same_bytes_and_another_reader_gets_another_tag() {
    let rows: Vec<_> = (0..5000)
        .map(|n| json!({"id": n, "body": storage::digest(&[n as u8, (n >> 8) as u8])}))
        .collect();
    let text = json!({"threads": rows, "stats": {"open": 3}, "actor": "commander"}).to_string();
    let read = || serde_json::from_str::<Value>(&text).unwrap();
    let (one, two) = (page(&read()), page(&read()));
    assert_eq!((&one.tag, &one.gzip), (&two.tag, &two.gzip));
    assert_eq!(body(&one), read());
    let other = Ready::by_content("stamp".into(), "another", read()).unwrap();
    assert_ne!(other.tag, one.tag);
    assert_eq!(body(&page(&json!({}))), json!({}));
    assert_eq!(body(&page(&json!({"stats": 1}))), json!({"stats": 1}));
}

#[test]
fn the_statistics_do_not_change_the_tag_even_where_they_make_the_body_large() {
    let rows: Vec<_> = (0..90_000u32)
        .map(|n| json!(storage::digest(&n.to_le_bytes())))
        .collect();
    let view = |length: usize| json!({"threads": rows, "stats": "x".repeat(length)});
    let (small, large) = (page(&view(1)), page(&view(4 << 20)));
    assert!(small.raw_bytes() < 8 << 20 && large.raw_bytes() > 8 << 20);
    assert_eq!(small.tag, large.tag);
    assert_eq!(body(&large), view(4 << 20));
    let mut whole = view(1);
    whole["threads"] = json!([rows.clone(), rows.clone()]);
    let twice = page(&whole);
    assert!(twice.raw_bytes() > 8 << 20);
    assert_eq!(twice.gzip, page(&whole).gzip);
    assert_eq!(body(&twice), whole);
}
