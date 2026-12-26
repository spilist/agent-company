use super::*;

#[test]
fn an_awaited_log_is_imported_and_a_rewritten_one_flagged_or_imported_without_erasing_the_archived_words()
 {
    let (w, home) = watched();
    let path = home.join("a.jsonl");
    let second = typed(A, "a-2", 2, "Second words.");
    hook(&home, &[(A, &path, at(1))]);
    let shown = w.show()["terminal"].clone();
    assert!(behind(&shown, &[]), "{shown}");
    log(
        &path,
        &[typed(A, "a-1", 1, "Alpha words here."), second.clone()],
    );
    terminal_until(&w, &[], &["a-1", "a-2"]);
    let read = |log: &str, captured_later: Value| {
        let shown = w.show()["terminal"].clone();
        let reach = reach_of(&shown, A);
        assert_eq!(reach["log"], log, "{shown}");
        assert_eq!(reach["captured_later"], captured_later, "{shown}");
        assert_eq!(shown["statements"][0]["text"], "Alpha words here.");
    };
    read("matches", json!(0));
    let changed = [
        typed(A, "a-1", 1, "Omega words here."),
        second,
        typed(A, "a-3", 3, "Third."),
    ];
    for rows in [&changed[..2], &changed] {
        log(&path, rows);
        read("changed", Value::Null);
    }
    log(&path, &[typed(A, "b-1", 4, "A shorter log.")]);
    terminal_until(&w, &["a-1", "a-2"], &["a-1", "a-2", "b-1"]);
    read("matches", json!(0));
}
