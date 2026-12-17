use super::*;

/// The reader's limit at 4096 bytes, which a registered ID can reach but which would cost one more
/// workspace to show, the refusal of an empty ID or a negative cursor, which no registration or
/// store yields, and a store that vanishes between the nearest-input read and the count.
#[test]
fn the_reader_limit_and_a_vanished_store_hold_without_a_workspace() {
    assert!(reader_arguments(&"x".repeat(ARGUMENT_BYTES), 0).is_some());
    assert_eq!(reader_arguments(&"x".repeat(ARGUMENT_BYTES + 1), 0), None);
    assert_eq!(reader_arguments("", 7), None);
    assert_eq!(reader_arguments("p", -1), None);
    let dir = tempfile::tempdir().unwrap();
    let gone = terminal_after(&dir.path().join("absent.sqlite3"), "prov-1", 20, 0);
    assert_eq!(gone["state"], "unknown");
}
