//! Replies GitHub allows must fit the transport bound of the read that carries them.
use super::{Fixture, comment, state, tick_at};
use crate::workspace::landing::github::GitHub;
use serde_json::{Value, json};

fn large(id: u64, updated: &str) -> Value {
    comment(id, updated, &format!("{id} {}", "a".repeat(1000)))
}

fn large_items(count: u64) -> Vec<Value> {
    (1..=count)
        .map(|id| large(id, "2026-12-20T00:00:00Z"))
        .collect()
}

#[test]
fn a_page_of_large_comments_notifies_instead_of_retrying() {
    let f = Fixture::new(state(Vec::new()));
    f.open();
    f.ask("ask-q1").unwrap();
    f.set_state(state(large_items(70)));
    tick_at(&f.root, &f.fake, Some(1000)).unwrap();
    let watch = f.watch("ask-q1");
    assert!(watch["stopped_at"].is_null(), "{watch}");
    assert!(watch["last_error"].is_null(), "{watch}");
    assert_eq!(f.notices().len(), 70);

    let mut edited = large_items(70);
    edited[69] = comment(70, "2026-12-20T00:05:00Z", "edited large answer");
    f.set_state(state(edited));
    tick_at(&f.root, &f.fake, Some(1031)).unwrap();
    let rows = f.notices();
    assert_eq!(rows.len(), 71, "{rows:?}");
    assert!(rows[70].2.contains("edited large answer"));
}

#[test]
fn a_populated_issue_of_large_comments_takes_its_baseline() {
    let f = Fixture::new(state(large_items(70)));
    f.open();
    f.ask("ask-q1").unwrap();
    let mut comments = large_items(70);
    comments.push(comment(71, "2026-12-20T00:01:00Z", "new answer"));
    f.set_state(state(comments));
    tick_at(&f.root, &f.fake, Some(1000)).unwrap();
    let rows = f.notices();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].2.contains("new answer"));
}

#[test]
fn a_long_issue_body_does_not_block_the_watch() {
    let with_body = |comments: Vec<Value>| {
        let mut value = state(comments);
        value["issues"]["example/project#42"]["body"] = json!("본".repeat(30_000));
        value
    };
    let f = Fixture::new(with_body(Vec::new()));
    f.open();
    f.ask("ask-q1").unwrap();
    f.set_state(with_body(vec![comment(
        1,
        "2026-12-20T00:01:00Z",
        "answer under a long issue",
    )]));
    tick_at(&f.root, &f.fake, Some(1000)).unwrap();
    let watch = f.watch("ask-q1");
    assert!(watch["last_error"].is_null(), "{watch}");
    assert_eq!(f.notices().len(), 1);
}

#[test]
fn the_external_review_listing_reads_comments_of_the_largest_allowed_size() {
    // Control characters cost the most bytes per character once JSON escapes them.
    let widest: String = "\u{1}".repeat(65536);
    let comments: Vec<Value> = (1..=3)
        .map(|id| comment(id, "2026-12-20T00:00:00Z", &widest))
        .chain(large_items(70).into_iter().map(|mut item| {
            item["id"] = json!(item["id"].as_u64().unwrap() + 3);
            item
        }))
        .collect();
    let f = Fixture::new(state(comments));
    let github = GitHub {
        repository: "example/project",
        executable: &f.fake,
    };
    let items = github.issue_comments(42).unwrap();
    assert_eq!(items.len(), 73);
    assert_eq!(items[0]["body"].as_str().unwrap().chars().count(), 65536);
}
