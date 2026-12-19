use serde_json::json;

use super::render::render_changes;

#[test]
fn a_generated_rust_output_needs_a_changed_promise_rule() {
    let before = json!([
        [
            "generated-output::promise::assembled",
            [["generated Rust\nold overdue rule"]]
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
            [["generated Rust\nnew overdue rule"]]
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
            [["generated Rust\nnew overdue rule"]]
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
        ["generated-output::schedule::assembled", [["Rust body"]]],
        ["generated-output::schedule::tla_due", [["due fragment"]]],
        [
            "generated-output::schedule::tla",
            [["header\ndue fragment\nfooter"]]
        ],
        ["schedule::period", [[100]]],
        ["schedule::due", [[0, 10, true]]]
    ]);
    let hidden = json!([
        ["generated-output::schedule::assembled", [["Rust body"]]],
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
        ["generated-output::schedule::assembled", [["Rust body"]]],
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
fn a_duty_named_fragment_uses_only_its_sampled_rule() {
    let before = json!([
        [
            "generated-output::duty::assembled",
            [
                [
                    "header\nfn hidden(character: char) -> bool { matches!(character as u32, 0..=1) }"
                ]
            ]
        ],
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { matches!(character as u32, 0..=1) }"]]
        ],
        ["duty::duty_key", [["worker", "old key"]]],
        ["duty::hidden_ranges", [[0, 1]]]
    ]);
    let hidden = json!([
        [
            "generated-output::duty::assembled",
            [
                [
                    "header\nfn hidden(character: char) -> bool { matches!(character as u32, 0..=2) }"
                ]
            ]
        ],
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { matches!(character as u32, 0..=2) }"]]
        ],
        ["duty::duty_key", [["worker", "new key"]]],
        ["duty::hidden_ranges", [[0, 1]]]
    ]);
    assert!(
        render_changes(&before, &hidden)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for duty")
    );
    let after = json!([
        [
            "generated-output::duty::assembled",
            [
                [
                    "header\nfn hidden(character: char) -> bool { matches!(character as u32, 0..=2) }"
                ]
            ]
        ],
        [
            "generated-output::duty::manual_hidden",
            [["fn hidden(character: char) -> bool { matches!(character as u32, 0..=2) }"]]
        ],
        ["duty::duty_key", [["worker", "old key"]]],
        ["duty::hidden_ranges", [[0, 2]]]
    ]);
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(table.contains("| duty::hidden_ranges |"), "{table}");
}

#[test]
fn company_visible_output_needs_the_visible_rule_sample() {
    let before = json!([
        [
            "generated-output::company::assembled",
            [["header\nold visible"]]
        ],
        ["generated-output::company::rule_visible", [["old visible"]]],
        ["company::visible", [[true]]]
    ]);
    let hidden = json!([
        [
            "generated-output::company::assembled",
            [["header\nnew visible"]]
        ],
        ["generated-output::company::rule_visible", [["new visible"]]],
        ["company::visible", [[true]]]
    ]);
    assert!(
        render_changes(&before, &hidden)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for company")
    );
    let explained = json!([
        [
            "generated-output::company::assembled",
            [["header\nnew visible"]]
        ],
        ["generated-output::company::rule_visible", [["new visible"]]],
        ["company::visible", [[false]]]
    ]);
    let table = render_changes(&before, &explained).unwrap().unwrap();
    assert!(table.contains("| company::visible |"), "{table}");
}

#[test]
fn an_unsampled_generated_part_cannot_borrow_a_rule_change() {
    let before = json!([
        [
            "generated-output::company::part_VisibleView",
            [["old view"]]
        ],
        ["company::visible", [[true]]]
    ]);
    let after = json!([
        [
            "generated-output::company::part_VisibleView",
            [["new view"]]
        ],
        ["company::visible", [[false]]]
    ]);
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for company")
    );
}

#[test]
fn journal_generated_rust_needs_its_sampled_rule() {
    let before = json!([
        [
            "generated-output::journal::assembled",
            [["generated Rust\nold token check"]]
        ],
        [
            "generated-output::journal::rule_tokens_match",
            [["old token check"]]
        ],
        ["journal::tokens_match", [[true, 1, 2]]]
    ]);
    let hidden = json!([
        [
            "generated-output::journal::assembled",
            [["generated Rust\nnew token check"]]
        ],
        [
            "generated-output::journal::rule_tokens_match",
            [["new token check"]]
        ],
        ["journal::tokens_match", [[true, 1, 2]]]
    ]);
    assert!(
        render_changes(&before, &hidden)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for journal")
    );
    let explained = json!([
        [
            "generated-output::journal::assembled",
            [["generated Rust\nnew token check"]]
        ],
        [
            "generated-output::journal::rule_tokens_match",
            [["new token check"]]
        ],
        ["journal::tokens_match", [[false, 1, 2]]]
    ]);
    let table = render_changes(&before, &explained).unwrap().unwrap();
    assert!(table.contains("| journal::tokens_match |"), "{table}");
}

#[test]
fn a_committed_artifact_needs_the_computed_output_and_rule_change() {
    let before = json!([
        [
            "generated-output::promise::assembled",
            [["computed\nold deadline check"]]
        ],
        [
            "generated-output::promise::artifact",
            [["computed\nold deadline check"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["old deadline check"]]
        ],
        ["promise::promise_overdue", [[0, 1]]]
    ]);
    let transformed = json!([
        [
            "generated-output::promise::assembled",
            [["computed\nold deadline check"]]
        ],
        [
            "generated-output::promise::artifact",
            [["transformed\nold deadline check"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["old deadline check"]]
        ],
        ["promise::promise_overdue", [[0, 1]]]
    ]);
    assert!(
        render_changes(&before, &transformed)
            .unwrap_err()
            .to_string()
            .contains("does not match its computed assembly")
    );
    let explained = json!([
        [
            "generated-output::promise::assembled",
            [["computed\nnew deadline check"]]
        ],
        [
            "generated-output::promise::artifact",
            [["computed\nnew deadline check"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["new deadline check"]]
        ],
        ["promise::promise_overdue", [[1, 1]]]
    ]);
    let table = render_changes(&before, &explained).unwrap().unwrap();
    assert!(table.contains("| promise::promise_overdue |"), "{table}");
}

#[test]
fn a_regenerated_provider_artifact_uses_its_sampled_category() {
    let before = json!([
        [
            "generated-output::provider::assembled",
            [["generated provider\nold table"]]
        ],
        [
            "generated-output::provider::artifact",
            [["generated provider\nold table"]]
        ],
        ["generated-output::provider::category", [["old table"]]],
        ["provider::category", [[96, "lower"]]]
    ]);
    let after = json!([
        [
            "generated-output::provider::assembled",
            [["generated provider\nnew table"]]
        ],
        [
            "generated-output::provider::artifact",
            [["generated provider\nnew table"]]
        ],
        ["generated-output::provider::category", [["new table"]]],
        ["provider::category", [[96, "changed"]]]
    ]);
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(table.contains("| provider::category |"), "{table}");
}

#[test]
fn an_assembly_cannot_add_production_code_around_its_changed_fragment() {
    let before = json!([
        [
            "generated-output::promise::assembled",
            [["// generated\nold rule"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["old rule"]]
        ],
        ["promise::promise_overdue", [[true]]]
    ]);
    let after = json!([
        [
            "generated-output::promise::assembled",
            [["pub fn bypass() {}\n// generated\nnew rule"]]
        ],
        [
            "generated-output::promise::rule_promise_overdue",
            [["new rule"]]
        ],
        ["promise::promise_overdue", [[false]]]
    ]);
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("changes outside its sampled rule fragments")
    );
}

#[test]
fn a_handwritten_consumer_change_is_refused() {
    let before = json!([
        [
            "generated-output::company::consumer_source",
            [["generated::visible(&view.members, &edge.source, &edge.target)"]]
        ],
        ["company::visible", [[true]]]
    ]);
    let after = json!([
        [
            "generated-output::company::consumer_source",
            [["generated::visible(&view.members[..3], &edge.source, &edge.target)"]]
        ],
        ["company::visible", [[false]]]
    ]);
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for company")
    );
}

#[test]
fn a_docs_manual_profile_needs_its_own_sample() {
    let before = json!([
        [
            "generated-output::docs::assembled",
            [["header\nold profile"]]
        ],
        [
            "generated-output::docs::manual_profile_adr",
            [["old profile"]]
        ],
        ["docs::sourceAllowed", [[true]]],
        ["docs-manual::profile_source_adr", [["old profile"]]]
    ]);
    let hidden = json!([
        [
            "generated-output::docs::assembled",
            [["header\nnew profile"]]
        ],
        [
            "generated-output::docs::manual_profile_adr",
            [["new profile"]]
        ],
        ["docs::sourceAllowed", [[false]]],
        ["docs-manual::profile_source_adr", [["old profile"]]]
    ]);
    assert!(
        render_changes(&before, &hidden)
            .unwrap_err()
            .to_string()
            .contains("changed without a changed sampled rule for docs")
    );
    let explained = json!([
        [
            "generated-output::docs::assembled",
            [["header\nnew profile"]]
        ],
        [
            "generated-output::docs::manual_profile_adr",
            [["new profile"]]
        ],
        ["docs::sourceAllowed", [[true]]],
        ["docs-manual::profile_source_adr", [["new profile"]]]
    ]);
    let table = render_changes(&before, &explained).unwrap().unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_adr |"),
        "{table}"
    );
}

#[test]
fn an_appended_docs_rule_value_cannot_hide_a_predicate_change() {
    let rule = |suffixes: &[&str]| {
        json!([[
            {
                "check": {"op": "suffix_free", "suffixes": suffixes},
                "conditions": [],
                "id": "file.archive",
                "message": format!("must not end with: {}.", suffixes.join(", ")),
                "path": ["name"]
            }
        ]])
    };
    let fragment = |suffixes: &[&str], negated: bool| {
        format!(
            "if {}suffix_free(&[{}]) {{ push(\"must not end with: {}.\") }}",
            if negated { "!" } else { "" },
            suffixes
                .iter()
                .map(|suffix| format!("\"{suffix}\""))
                .collect::<Vec<_>>()
                .join(", "),
            suffixes.join(", ")
        )
    };
    let before = json!([
        [
            "generated-output::docs::assembled",
            [[fragment(&[".7z"], false)]]
        ],
        [
            "generated-output::docs::manual_profile_files",
            [[fragment(&[".7z"], false)]]
        ],
        ["docs-manual::profile_source_files", rule(&[".7z"])]
    ]);
    let after = json!([
        [
            "generated-output::docs::assembled",
            [[fragment(&[".7z", ".rar"], false)]]
        ],
        [
            "generated-output::docs::manual_profile_files",
            [[fragment(&[".7z", ".rar"], false)]]
        ],
        ["docs-manual::profile_source_files", rule(&[".7z", ".rar"])]
    ]);
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_files |"),
        "{table}"
    );
    let hidden = json!([
        [
            "generated-output::docs::assembled",
            [[fragment(&[".7z", ".rar"], true)]]
        ],
        [
            "generated-output::docs::manual_profile_files",
            [[fragment(&[".7z", ".rar"], true)]]
        ],
        ["docs-manual::profile_source_files", rule(&[".7z", ".rar"])]
    ]);
    let error = render_changes(&before, &hidden).unwrap_err().to_string();
    assert!(
        error.contains("changes outside its sampled rule values"),
        "{error}"
    );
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
