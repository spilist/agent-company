use super::*;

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
