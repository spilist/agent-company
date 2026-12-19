use serde_json::json;

use super::super::render::render_changes;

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
