use super::*;

fn design() -> Draft {
    Draft {
        key: "design-contract".into(), title: "Preserve intent".into(), labels: vec!["Design".into()], expected: None,
        body: "Keep a request connected to its implementation.\n\n## Existing practice\n\nThe legacy journal already uses SQLite for intake.\n\n## Comparison\n\n| Option | Capability and tradeoffs | Evidence |\n|---|---|---|\n| SQLite | Atomic intake | Transaction probe |\n| Files | Easy reading, own locking | Interruption probe |\n| Remote store | Shared access, remote dependency | Availability probe |\n\n## Smaller alternative\n\nConsidered an append-only file; dropped because retries duplicate lines.\n\n## Rule placement\n\n| Rule | Lives in | Why a model cannot hold it | Remaining test |\n|---|---|---|---|\n| A retry replays its receipt | Lean | | |\n| Busy database backoff | Handwritten | SQLite timing is outside the model | Process test |\n\n## Recommendation\n\nUse SQLite while one controller owns writes.\n\n## Acceptance\n\nA retry preserves the request without duplication.".into(),
    }
}

#[test]
fn draft_facts_rejects_duplicate_acceptance_and_wrong_column() {
    let valid = design();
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
