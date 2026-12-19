use serde_json::json;

use super::render::render_changes;

#[test]
fn a_generated_rust_output_needs_a_changed_promise_rule() {
    let before = json!([
        [
            "generated-output::promise::assembled",
            [["old generated Rust\nold overdue rule"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["old overdue rule"]]
        ],
        ["promise::promise_overdue", [[true, 1, 2, false]]]
    ]);
    let hidden = json!([
        [
            "generated-output::promise::assembled",
            [["unsampled generated Rust change\nnew overdue rule"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["new overdue rule"]]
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
            "generated-output::promise::assembled",
            [["new generated Rust\nnew overdue rule"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["new overdue rule"]]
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

#[test]
fn a_repository_rust_rule_cannot_hide_behind_an_unrelated_sample() {
    let before = json!([
        [
            "generated-output::repository-rust::assembled",
            [["header\nfn listed old\nfn infer same"]]
        ],
        [
            "generated-output::repository-rust::rule_listed_area",
            [["fn listed old"]]
        ],
        [
            "generated-output::repository-rust::rule_infer_page",
            [["fn infer same"]]
        ],
        ["repository::listed_area", [[0, 1, true]]],
        ["repository::infer_page", [[false, true, true]]]
    ]);
    let hidden = json!([
        [
            "generated-output::repository-rust::assembled",
            [["header\nfn listed new\nfn infer same"]]
        ],
        [
            "generated-output::repository-rust::rule_listed_area",
            [["fn listed new"]]
        ],
        [
            "generated-output::repository-rust::rule_infer_page",
            [["fn infer same"]]
        ],
        ["repository::listed_area", [[0, 1, true]]],
        ["repository::infer_page", [[false, true, false]]]
    ]);
    assert!(
        render_changes(&before, &hidden)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for repository-rust")
    );
    let explained = json!([
        [
            "generated-output::repository-rust::assembled",
            [["header\nfn listed new\nfn infer same"]]
        ],
        [
            "generated-output::repository-rust::rule_listed_area",
            [["fn listed new"]]
        ],
        [
            "generated-output::repository-rust::rule_infer_page",
            [["fn infer same"]]
        ],
        ["repository::listed_area", [[0, 1, false]]],
        ["repository::infer_page", [[false, true, false]]]
    ]);
    let table = render_changes(&before, &explained).unwrap().unwrap();
    assert!(table.contains("| repository::listed_area |"), "{table}");
}
