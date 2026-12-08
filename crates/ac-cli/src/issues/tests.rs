use super::*;

fn design() -> Draft {
    Draft {
        key: "design-contract".into(), title: "Preserve intent".into(), labels: vec!["Design".into()], expected: None,
        body: "Keep a request connected to its implementation.\n\n## Existing practice\n\nThe legacy journal already uses SQLite for intake.\n\n## Comparison\n\n| Option | Capability and tradeoffs | Evidence |\n|---|---|---|\n| SQLite | Atomic intake | Transaction probe |\n| Files | Easy reading, own locking | Interruption probe |\n| Remote store | Shared access, remote dependency | Availability probe |\n\n## Smaller alternative\n\nConsidered an append-only file; dropped because retries duplicate lines.\n\n## Rule placement\n\n| Rule | Lives in | Why a model cannot hold it | Remaining test |\n|---|---|---|---|\n| A retry replays its receipt | Lean | | |\n| Busy database backoff | Handwritten | SQLite timing is outside the model | Process test |\n\n## Recommendation\n\nUse SQLite while one controller owns writes.\n\n## Acceptance\n\nA retry preserves the request without duplication.".into(),
    }
}

#[test]
fn actual_markdown_boundary_rejects_missing_or_disguised_comparison_evidence() {
    let valid = design();
    assert!(generated::check(&draft_facts(&valid).unwrap()).is_empty());
    let table = valid.body[valid.body.find("| Rule |").unwrap()..]
        .split("\n\n")
        .next()
        .unwrap();
    let without_rules = Draft {
        body: valid
            .body
            .replace(table, &format!("`{}`", generated::NO_RULES)),
        ..design()
    };
    assert!(generated::check(&draft_facts(&without_rules).unwrap()).is_empty());
    for body in [
        valid.body.replace(
            "| Files | Easy reading, own locking | Interruption probe |\n",
            "",
        ),
        valid.body.replace("| Interruption probe |", "| |"),
        valid.body.replace("| Files |", "| SQLite |"),
        valid
            .body
            .replace("## Comparison", "```markdown\n## Comparison")
            .replace("## Recommendation", "```\n\n## Recommendation"),
        valid.body.replace("## Acceptance", "## Not acceptance"),
        valid.body.replace("## Smaller alternative", "## Other"),
        valid
            .body
            .replace("## Existing practice", "## Other practice"),
        valid.body.replace("## Rule placement", "## Other"),
        valid.body.replace(table, "No rules."),
        valid
            .body
            .replace(table, &format!("```\n{}\n```", generated::NO_RULES)),
        valid
            .body
            .replace(table, &format!("{}\n\n{table}", generated::NO_RULES)),
        valid
            .body
            .replace("| SQLite timing is outside the model |", "| |"),
        valid.body.replace("| Process test |", "| |"),
        valid.body.replace("| Lean |", "| Rust |"),
        valid.body.replace("| A retry replays its receipt |", "| |"),
    ] {
        let changed = Draft { body, ..design() };
        assert!(!generated::check(&draft_facts(&changed).unwrap()).is_empty());
    }
    let mut duplicate = design();
    duplicate
        .body
        .push_str("\n\n## Acceptance\n\nAnother outcome.");
    assert!(draft_facts(&duplicate).is_err());
    let columns = valid.body.replace("| Lives in |", "| Home |");
    assert!(
        draft_facts(&Draft {
            body: columns,
            ..design()
        })
        .is_err()
    );
}

#[test]
fn generated_admission_matches_lean_across_flags_alternative_boundaries_and_rule_rows() {
    let row = |rule, home: &str, reason, test| RuleRow {
        rule,
        home: home.into(),
        reason,
        test,
    };
    let tables = [
        vec![],
        vec![row(true, "Lean", false, false)],
        vec![
            row(true, "TLA+", false, false),
            row(true, "Handwritten", true, true),
        ],
        vec![
            row(true, "Lean", false, false),
            row(true, "Handwritten", false, true),
        ],
        vec![row(true, "Handwritten", true, false)],
        vec![row(false, "Lean", true, true)],
        vec![row(true, "lean", true, true)],
        vec![row(true, "", false, false)],
    ];
    let mut facts = Vec::new();
    for flags in 0..1024 {
        for alternatives in 1..4 {
            for rule_rows in &tables {
                facts.push(Facts {
                    title: flags & 1 != 0,
                    summary: flags & 2 != 0,
                    design: flags & 4 != 0,
                    existing_practice: flags & 512 != 0,
                    proposal: flags & 8 != 0,
                    alternatives,
                    comparison_evidence: flags & 16 != 0,
                    smaller_alternative: flags & 128 != 0,
                    no_rules: flags & 256 != 0,
                    rule_rows: rule_rows.clone(),
                    recommendation: flags & 32 != 0,
                    acceptance: flags & 64 != 0,
                });
            }
        }
    }
    let expected: Vec<[bool; 5]> = crate::test_lean::evaluate("issues", &facts);
    assert_eq!(
        expected,
        facts
            .iter()
            .map(|f| [
                generated::check(f).is_empty(),
                generated::check_note(false, false, f).is_empty(),
                generated::check_note(false, true, f).is_empty(),
                generated::check_note(true, false, f).is_empty(),
                generated::check_note(true, true, f).is_empty(),
            ])
            .collect::<Vec<_>>()
    );
}
