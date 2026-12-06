use super::*;

fn design() -> Draft {
    Draft {
        key: "design-contract".into(), title: "Preserve intent".into(), labels: vec!["Design".into()], expected: None,
        body: "Keep a request connected to its implementation.\n\n## Comparison\n\n| Option | Capability and tradeoffs | Evidence |\n|---|---|---|\n| SQLite | Atomic intake | Transaction probe |\n| Files | Easy reading, own locking | Interruption probe |\n| Remote store | Shared access, remote dependency | Availability probe |\n\n## Recommendation\n\nUse SQLite while one controller owns writes.\n\n## Acceptance\n\nA retry preserves the request without duplication.".into(),
    }
}

#[test]
fn actual_markdown_boundary_rejects_missing_or_disguised_comparison_evidence() {
    let valid = design();
    assert!(generated::check(&markdown::facts(&valid).unwrap()).is_empty());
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
    ] {
        let changed = Draft { body, ..design() };
        assert!(!generated::check(&markdown::facts(&changed).unwrap()).is_empty());
    }
    let mut duplicate = design();
    duplicate
        .body
        .push_str("\n\n## Acceptance\n\nAnother outcome.");
    assert!(markdown::facts(&duplicate).is_err());
}

#[test]
fn generated_admission_matches_lean_across_flags_and_alternative_boundaries() {
    let mut facts = Vec::new();
    for flags in 0..128 {
        for alternatives in 0..4 {
            facts.push(Facts {
                title: flags & 1 != 0,
                summary: flags & 2 != 0,
                design: flags & 4 != 0,
                proposal: flags & 8 != 0,
                alternatives,
                comparison_evidence: flags & 16 != 0,
                recommendation: flags & 32 != 0,
                acceptance: flags & 64 != 0,
            });
        }
    }
    let expected: Vec<bool> = crate::test_lean::evaluate("issues", &facts);
    assert_eq!(
        expected,
        facts
            .iter()
            .map(|f| generated::check(f).is_empty())
            .collect::<Vec<_>>()
    );
}
