use super::{Fixture, comment, state, tick_at};
use serde_json::Value;

fn baseline_items(count: u64) -> Vec<Value> {
    (1..=count)
        .map(|id| comment(id, "2026-12-20T00:00:00Z", "baseline"))
        .collect()
}

#[test]
fn complete_ten_page_listing_notifies_answer_and_edit_without_stopping() {
    let f = Fixture::new(state(baseline_items(999)));
    f.open();
    f.ask("ask-q1").unwrap();
    let mut comments = baseline_items(999);
    comments.push(comment(1000, "2026-12-20T00:01:00Z", "answer at bound"));
    f.set_state(state(comments));
    tick_at(&f.root, &f.fake, Some(1000)).unwrap();
    let watch = f.watch("ask-q1");
    assert!(watch["stopped_at"].is_null(), "{watch}");
    let rows = f.notices();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].2.contains("answer at bound"));

    let mut edited = baseline_items(999);
    edited.push(comment(
        1000,
        "2026-12-20T00:02:00Z",
        "edited answer at bound",
    ));
    f.set_state(state(edited));
    tick_at(&f.root, &f.fake, Some(1031)).unwrap();
    let rows = f.notices();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[1].2.contains("edited answer at bound"));
}

#[test]
fn listing_over_the_bound_still_stops_the_watch() {
    let f = Fixture::new(state(baseline_items(999)));
    f.open();
    f.ask("ask-q1").unwrap();
    let mut comments = baseline_items(999);
    comments.push(comment(1000, "2026-12-20T00:01:00Z", "answer at bound"));
    comments.push(comment(1001, "2026-12-20T00:02:00Z", "beyond bound"));
    f.set_state(state(comments));
    tick_at(&f.root, &f.fake, Some(1000)).unwrap();
    let watch = f.watch("ask-q1");
    assert_eq!(watch["stop_reason"], "too_many_comments", "{watch}");
    assert!(!watch["stopped_at"].is_null(), "{watch}");
    assert_eq!(
        watch["last_error"],
        "GitHub issue comments exceed watch bound"
    );
    assert!(f.notices().is_empty());
}
