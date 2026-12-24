use super::{Actor, App, BTreeSet, state};
use crate::{storage, workspace::store};
use serde_json::Value;

pub(super) fn differ(whole: &Value, narrow: &Value, at: &str, found: &mut Vec<String>) {
    match (whole, narrow) {
        (Value::Object(a), Value::Object(b)) => {
            for key in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
                differ(&whole[key], &narrow[key], &format!("{at}/{key}"), found);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (n, (a, b)) in a.iter().zip(b).enumerate() {
                differ(a, b, &format!("{at}/{n}"), found);
            }
        }
        _ if whole == narrow || at.ends_with("/observed_at") || at.ends_with("_seconds") => {}
        _ => found.push(format!("{at}: whole {whole:.200} narrow {narrow:.200}")),
    }
}

pub(super) fn built(app: &App, viewer: &str, thread: Option<&str>) -> [Value; 2] {
    [Some("board"), None].map(|screen| {
        let kind = screen.unwrap_or("full");
        let turn = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(app.views.turn(kind));
        let headers = state::ScreenHeaders::of(screen.is_some(), thread.map(str::to_owned), None);
        let (actor, selection) = (Actor(viewer.into()), state::Selection::of(None));
        let under = state::Under::Turn(&turn);
        let built = state::build(app, &actor, &selection, kind, None, &headers, under);
        built.unwrap().1.unwrap()
    })
}

pub(super) fn same(app: &App, step: &str, viewer: &str, thread: Option<&str>) {
    let [screen, full] = built(app, viewer, thread);
    let rows = |value: &Value| value.as_array().unwrap().clone();
    assert!(
        full["stats"].is_object()
            && screen["stats"].is_null()
            && screen["wiki"]["decisions_made"].is_null()
    );
    let mut found = vec![];
    let mut delivery = full["delivery"].clone();
    for pending in delivery["pending"].as_array_mut().unwrap() {
        pending.as_object_mut().unwrap().remove("messages");
    }
    differ(&delivery, &screen["delivery"], "/delivery", &mut found);
    let published = rows(&full["wiki"]["publications"]);
    let threads = rows(&full["threads"]);
    let publications = rows(&screen["wiki"]["publications"]);
    assert_eq!(published.len(), publications.len(), "after {step}");
    for (full, shown) in published.iter().zip(&publications) {
        for key in ["id", "proposal", "current", "status", "head"] {
            differ(
                &full[key],
                &shown[key],
                &format!("/publications/{key}"),
                &mut found,
            );
        }
    }
    let kept = |proposal: &Value| {
        let of = threads.iter().find(|row| row["id"] == proposal["thread"]);
        of.unwrap()["done"] != true
            || thread.is_some_and(|id| proposal["thread"] == id)
            || published
                .iter()
                .any(|row| row["proposal"] == proposal["id"])
    };
    let mut proposals = rows(&full["wiki"]["proposals"]);
    proposals.retain(kept);
    let shown = rows(&screen["wiki"]["proposals"]);
    assert_eq!(proposals.len(), shown.len(), "after {step}");
    for (full, shown) in proposals.iter().zip(&shown) {
        for key in [
            "id",
            "current",
            "review_ready",
            "status",
            "critique_status",
            "reviews_digest",
        ] {
            differ(
                &full[key],
                &shown[key],
                &format!("/proposals/{key}"),
                &mut found,
            );
        }
    }
    let open = threads
        .iter()
        .find(|row| thread.is_some_and(|id| row["id"] == id));
    let mut linked: BTreeSet<String> = rows(&full["interpretations"])
        .iter()
        .filter(|row| thread.is_some_and(|id| row["thread"] == id))
        .filter_map(|row| row["object"].as_str().map(str::to_owned))
        .collect();
    for task in full["journal"]["tasks"].as_array().unwrap() {
        let target = open.map(|open| &open["target"]["id"]);
        if target.is_some_and(|id| task["id"] == *id || task["mission"] == *id) {
            linked.insert(task["id"].as_str().unwrap().to_owned());
        }
    }
    let by_report = |rows: &mut Vec<Value>| rows.sort_by_key(|row| row["report"].to_string());
    let mut cards = rows(&full["wiki"]["report_reviews"]);
    cards.retain(|card| linked.contains(card["task"].as_str().unwrap()));
    let mut drawn = rows(&screen["wiki"]["report_reviews"]);
    by_report(&mut cards);
    by_report(&mut drawn);
    differ(&cards.into(), &drawn.into(), "/cards", &mut found);
    assert!(
        found.is_empty(),
        "after {step}, {viewer} at {thread:?}: {found:#?}"
    );
}

#[test]
fn both_connections_of_a_pair_read_the_same_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.sqlite3");
    store::initialize(dir.path()).unwrap();
    let writer = storage::database(&path).unwrap();
    writer
        .execute_batch(
            "PRAGMA journal_mode=WAL; CREATE TABLE count(n); INSERT INTO count VALUES(0)",
        )
        .unwrap();
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let writing = std::thread::spawn(move || {
        while stopped.try_recv() != Err(std::sync::mpsc::TryRecvError::Disconnected) {
            writer.execute("UPDATE count SET n=n+1", []).unwrap();
            std::thread::sleep(std::time::Duration::from_micros(500));
        }
    });
    let read = |db: &rusqlite::Connection| -> i64 {
        db.query_row("SELECT n FROM count", [], |row| row.get(0))
            .unwrap()
    };
    let mut seen = BTreeSet::new();
    while seen.len() < 200 {
        let (first, second) = storage::read_pair(&path).unwrap();
        assert_eq!(read(&first), read(&second));
        seen.insert(read(&first));
    }
    drop(stop);
    writing.join().unwrap();
}
