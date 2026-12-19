use serde_json::json;

use super::render::render_changes;

#[test]
fn a_generated_rust_output_needs_a_changed_promise_rule() {
    let before = json!([
        [
            "generated-output::promise::source",
            [["old generated Rust"]]
        ],
        ["promise::promise_overdue", [[true, 1, 2, false]]]
    ]);
    let hidden = json!([
        [
            "generated-output::promise::source",
            [["unsampled generated Rust change"]]
        ],
        ["promise::promise_overdue", [[true, 1, 2, false]]]
    ]);
    assert!(
        render_changes(&before, &hidden)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for promise")
    );
    let explained = json!([
        [
            "generated-output::promise::source",
            [["new generated Rust"]]
        ],
        ["promise::promise_overdue", [[true, 2, 4, true]]]
    ]);
    let table = render_changes(&before, &explained).unwrap().unwrap();
    assert!(table.contains("| promise::promise_overdue |"), "{table}");
}

#[test]
fn a_schedule_tla_change_cannot_hide_behind_an_unrelated_rule() {
    let before = json!([
        ["generated-output::schedule::tla_due", [["due fragment"]]],
        [
            "generated-output::schedule::tla",
            [["header\ndue fragment\nfooter"]]
        ],
        ["schedule::period", [[100]]],
        ["schedule::due", [[0, 10, true]]]
    ]);
    let hidden = json!([
        ["generated-output::schedule::tla_due", [["due fragment"]]],
        [
            "generated-output::schedule::tla",
            [["header\ndue fragment\nfooter\nunsampled definition"]]
        ],
        ["schedule::period", [[101]]],
        ["schedule::due", [[0, 10, true]]]
    ]);
    assert!(
        render_changes(&before, &hidden)
            .unwrap_err()
            .to_string()
            .contains("changed outside its sampled fragments")
    );
    let explained = json!([
        [
            "generated-output::schedule::tla_due",
            [["new due fragment"]]
        ],
        [
            "generated-output::schedule::tla",
            [["header\nnew due fragment\nfooter"]]
        ],
        ["schedule::period", [[100]]],
        ["schedule::due", [[10, 10, true]]]
    ]);
    let table = render_changes(&before, &explained).unwrap().unwrap();
    assert!(table.contains("| schedule::due |"), "{table}");
}

#[test]
fn a_duty_source_change_uses_the_sampled_duty_module() {
    let before = json!([
        ["generated-output::duty::source", [["old duty source"]]],
        ["duty::hidden_ranges", [[0, 1]]]
    ]);
    let after = json!([
        ["generated-output::duty::source", [["new duty source"]]],
        ["duty::hidden_ranges", [[0, 2]]]
    ]);
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(table.contains("| duty::hidden_ranges |"), "{table}");
}
