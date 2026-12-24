use super::{REPORTED, Read, TASK, answer, app, beside};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn proposals(
    root: &Path,
    apply: &dyn Fn(&str, &str, Value) -> Value,
    basis: &dyn Fn(&str) -> Value,
) {
    let propose = |key: &str| {
        apply(
            key,
            "second",
            json!({"operation":"propose","thread":REPORTED,"basis":basis(REPORTED),"title":key,"markdown":"Done.","critique":{"required":0,"reason":"Fixture","exception":null}}),
        )
    };
    let first = propose("closing");
    apply(
        "closed",
        "commander",
        json!({"operation":"publish","thread":REPORTED,"proposal":"closing","digest":first["result"]["digest"]}),
    );
    propose("folded");
    let [_, full] = beside::built(&app(root), "commander", None);
    assert_eq!(ids(&full), ["proposed", "closing", "folded"]);
}

fn ids(view: &Value) -> Vec<&str> {
    let rows = view["wiki"]["proposals"].as_array().unwrap();
    rows.iter().map(|row| row["id"].as_str().unwrap()).collect()
}

pub(super) fn only_the_published_one_is_sent(root: &Path) {
    let app = app(root);
    let [screen, full] = beside::built(&app, "commander", Some(TASK));
    let threads = full["threads"].as_array().unwrap();
    let done = threads.iter().find(|row| row["id"] == REPORTED).unwrap();
    assert_eq!(done["done"], true);
    assert_eq!(ids(&screen), ["proposed", "closing"]);
    let [screen, _] = beside::built(&app, "commander", Some(REPORTED));
    assert_eq!(ids(&screen), ["proposed", "closing", "folded"]);
}

pub(super) fn another_boards_reviews_are_not_read(root: &Path, db: &rusqlite::Connection) {
    let mission: String = db
        .query_row(
            "SELECT 'mission:'||json_extract(document,'$.mission') FROM tasks WHERE id=?1",
            [TASK],
            |row| row.get(0),
        )
        .unwrap();
    let broken = "UPDATE workspace_reviews SET document='{}' WHERE proposal='proposed'";
    assert_eq!(db.execute(broken, []).unwrap(), 1);
    let read = Read::Board(&mission, Some(TASK));
    let view = answer(&app(root), "commander", read, true);
    assert_eq!(ids(&view), [""; 0]);
}
