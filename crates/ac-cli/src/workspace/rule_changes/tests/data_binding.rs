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

#[test]
fn a_single_digit_docs_value_binds_its_generated_change() {
    let render = |value: &str| {
        json!([
            [
                "generated-output::docs::manual_profile_adr",
                [[format!(
                    "if !texts(read(doc), {value}) {{ push_err() }}; if texts(read(other), 1) {{ unchanged() }}"
                )]]
            ],
            ["docs-manual::profile_source_adr", [[value]]]
        ])
    };
    let before = render("0");
    let after = render("1");
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_adr |"),
        "{table}"
    );
}

#[test]
fn a_relation_diagnostic_cannot_hide_a_reversed_predicate() {
    let render = |message: &str, negated: bool| {
        json!([
            [
                "generated-output::docs::manual_relation",
                [[format!(
                    "if {}nonempty_text(target) {{ errors.push(\"{message}\"); }}",
                    if negated { "!" } else { "" }
                )]]
            ],
            ["docs-manual::relation_rule", [[message]]]
        ])
    };
    let before = render("old relation message", true);
    let after = render("new relation message", false);
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("outside its sampled rule values")
    );
}

#[test]
fn another_profile_value_cannot_explain_a_file_size_change() {
    let render = |size: &str, minimum: &str| {
        json!([
            [
                "generated-output::docs::manual_profile_files",
                [[format!("if at_most(read(doc), {size}) {{ push_err() }}")]]
            ],
            [
                "generated-output::docs::manual_profile_adr",
                [[format!("if texts(read(doc), {minimum}) {{ push_err() }}")]]
            ],
            ["docs-manual::profile_source_files", [["102400"]]],
            ["docs-manual::profile_source_adr", [[minimum]]]
        ])
    };
    let before = render("102400", "0");
    let after = render("112400", "1");
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("manual_profile_files")
    );
}

#[test]
fn a_quoted_docs_diagnostic_binds_its_escaped_rust_literal() {
    let render = |label: &str| {
        let message = format!("Keep \"{label}\" bytes");
        json!([
            [
                "generated-output::docs::manual_profile_files",
                [[format!("errors.push(\"Keep \\\"{label}\\\" bytes\");")]]
            ],
            ["docs-manual::profile_source_files", [[message]]]
        ])
    };
    let before = render("archive");
    let after = render("files");
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_files |"),
        "{table}"
    );
}

#[test]
fn the_docs_document_constant_binds_its_sampled_rules() {
    let render = |size: &str, document: &str| {
        let fragment = format!("if !at_most(read(doc), {size}) {{ errors.push(\"{document}\"); }}");
        json!([
            [
                "generated-output::docs::assembled",
                [[format!(
                    "header\n{fragment}\npub const RULES: &str = \"{document}\";\n"
                )]]
            ],
            ["generated-output::docs::document", [[document]]],
            ["generated-output::docs::manual_profile_files", [[fragment]]],
            [
                "docs-manual::profile_source_files",
                [[json!({"size": size, "message": document})]]
            ]
        ])
    };
    let before = render("102400", "old docs in two places: old docs");
    let after = render("102401", "new docs in two places: new docs");
    let table = render_changes(&before, &after).unwrap().unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_files |"),
        "{table}"
    );
}

#[test]
fn duty_behavior_outside_the_sampled_ranges_is_refused() {
    let fragment = |range: &str, wrapper: bool| {
        if wrapper {
            format!(
                "pub fn hidden(character: char) -> bool {{\n    character == 'X' || helper(character)\n}}\nfn helper(character: char) -> bool {{\n    matches!(character as u32,\n        | {range}\n    )\n}}\n"
            )
        } else {
            format!(
                "pub fn hidden(character: char) -> bool {{\n    matches!(character as u32,\n        | {range}\n    )\n}}\n"
            )
        }
    };
    let before = json!([
        [
            "generated-output::duty::manual_hidden",
            [[fragment("66..=66", false)]]
        ],
        ["duty::hidden_ranges", [[66, 66]]]
    ]);
    let after = json!([
        [
            "generated-output::duty::manual_hidden",
            [[fragment("66..=67", true)]]
        ],
        ["duty::hidden_ranges", [[66, 67]]]
    ]);
    assert!(
        render_changes(&before, &after)
            .unwrap_err()
            .to_string()
            .contains("unsampled pattern")
    );
}

#[test]
fn a_profile_scalar_cannot_explain_another_rules_generated_change() {
    let source = |sources_path: &str, accepted_path: &str| {
        json!([[
            [
                "adr",
                null,
                [
                    {
                        "check": {"op": "texts", "minimum": 0},
                        "conditions": [],
                        "id": "adr.sources",
                        "message": "sources must be a list",
                        "path": [sources_path]
                    },
                    {
                        "check": {"op": "texts", "minimum": 1},
                        "conditions": [{"equals": "accepted", "path": ["status"]}],
                        "id": "adr.accepted-sources",
                        "message": "accepted sources must be nonempty",
                        "path": [accepted_path]
                    }
                ]
            ]
        ]])
    };
    let fragment = |sources: &str, accepted: &str| {
        format!(
            "if !texts(read(doc, &[\"{sources}\"]), 0) {{ errors.push(Violation::new(\"adr.sources\", \"...\")); }}\nif !texts(read(doc, &[\"{accepted}\"]), 1) {{ errors.push(Violation::new(\"adr.accepted-sources\", \"...\")); }}"
        )
    };
    let render = |sources: &str, accepted: &str, sources_sample: &str, accepted_sample: &str| {
        json!([
            [
                "generated-output::docs::manual_profile_adr",
                [[fragment(sources, accepted)]]
            ],
            [
                "docs-manual::profile_source_adr",
                source(sources_sample, accepted_sample)
            ]
        ])
    };
    let before = render("sources", "sources", "sources", "sources");
    let valid = render("references", "sources", "references", "sources");
    assert!(
        render_changes(&before, &valid)
            .unwrap()
            .unwrap()
            .contains("| docs-manual::profile_source_adr |")
    );
    let hidden = render("references", "references", "references", "sources");
    let error = render_changes(&before, &hidden).unwrap_err().to_string();
    assert!(
        error.contains("changes outside its sampled rule values"),
        "{error}"
    );
    let misplaced = render("sources", "references", "references", "sources");
    let error = render_changes(&before, &misplaced).unwrap_err().to_string();
    assert!(
        error.contains("changes outside its sampled rule values"),
        "{error}"
    );
}

#[test]
fn a_required_rule_diagnostic_binds_its_generated_change() {
    let rule = |id: &str, message: &str| {
        json!({
            "check": {"op": "object"},
            "conditions": [],
            "id": id,
            "message": message,
            "path": []
        })
    };
    let fragment = |message: &str| {
        format!(
            "let Some(doc) = metadata else {{ return vec![Violation::new(\"adr.frontmatter\", \"{message}\")]; }};"
        )
    };
    let render = |message: &str| {
        let document = format!(
            "| Rule | Applies when metadata is present | Required action |\n|---|---|---|\n| `adr.other` | always | Another rule remains unchanged. |\n\n## adr\n\nCheck adr.sources and start an ADR with {message}\n"
        );
        json!([
            [
                "generated-output::docs::manual_profile_adr",
                [[fragment(message)]]
            ],
            ["generated-output::docs::document", [[document]]],
            [
                "docs-manual::profile_source_adr",
                [[
                    "adr",
                    [
                        rule("adr.frontmatter", message),
                        rule("adr.other", "Another rule remains unchanged."),
                        rule("adr.sources", "sources must be a list."),
                        []
                    ]
                ]]
            ]
        ])
    };
    let table = render_changes(
        &render("Start an ADR with metadata."),
        &render("Begin an ADR with metadata."),
    )
    .unwrap()
    .unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_adr |"),
        "{table}"
    );
}

#[test]
fn a_renamed_rule_id_uses_the_old_and_new_names_on_their_own_sides() {
    let render = |id: &str| {
        json!([
            [
                "generated-output::docs::manual_profile_adr",
                [[format!(
                    "if !texts(read(doc, &[\"sources\"]), 0) {{ errors.push(Violation::new(\"{id}\", \"...\")); }}"
                )]]
            ],
            [
                "docs-manual::profile_source_adr",
                [[
                    "adr",
                    [[{
                        "check": {"op": "texts", "minimum": 0},
                        "conditions": [],
                        "id": id,
                        "message": "sources must be a list",
                        "path": ["sources"]
                    }]]
                ]]
            ]
        ])
    };
    let table = render_changes(&render("adr.sources"), &render("adr.source-list"))
        .unwrap()
        .unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_adr |"),
        "{table}"
    );
}

#[test]
fn one_substituted_read_cannot_leave_its_old_value_in_the_same_rule() {
    let render = |first: &str, second: &str| {
        let code = format!(
            "if !(read(doc, &[\"{first}\"]).is_null() || nonempty_text(read(doc, &[\"{second}\"]))) {{ errors.push(Violation::new(\"relation.revision\", \"...\")); }}"
        );
        json!([
            ["generated-output::docs::manual_profile_relation", [[code]]],
            [
                "docs-manual::profile_source_relation",
                [[
                    "relation",
                    [[{
                        "check": {"op": "texts", "minimum": 0},
                        "conditions": [],
                        "id": "relation.revision",
                        "message": "revision must be text",
                        "path": [first]
                    }]]
                ]]
            ]
        ])
    };
    let error = render_changes(&render("revision", "revision"), &render("rev", "revision"))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("changes outside its sampled rule values"),
        "{error}"
    );
    let table = render_changes(&render("revision", "revision"), &render("rev", "rev"))
        .unwrap()
        .unwrap();
    assert!(
        table.contains("| docs-manual::profile_source_relation |"),
        "{table}"
    );
}
