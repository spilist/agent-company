use super::generated;
use serde_json::{Value, json};

#[test]
fn source_origin_decisions_match_the_lean_contract() {
    let mut cases = Vec::new();
    let mut actual = Vec::new();
    for human in [false, true] {
        for internal in [false, true] {
            cases.push(json!({"human":human,"internal":internal}));
            actual.push(json!({"origin":generated::classify(human, internal),
                "permitted":generated::permits_human_source(human, internal)}));
        }
    }
    let expected: Vec<Value> =
        crate::test_lean::evaluate_operation("journal", "source-origin-eval", &cases);
    assert_eq!(actual, expected);
    assert_eq!(actual[1]["origin"], "internal");
    assert_eq!(actual[2]["permitted"], true);
    assert_eq!(actual[3]["origin"], "conflict");
    assert_eq!(actual[3]["permitted"], false);
}

#[test]
fn statement_origin_decisions_match_the_lean_contract() {
    use generated::{Mention, Row, Standing, attribute_all, marked, standing};
    let mut cases = Vec::new();
    let mut actual = Vec::new();
    for bits in 0..8 {
        let bit = |i| bits & (1 << i) != 0;
        for phase in [
            "pending",
            "uncertain",
            "submitted",
            "received",
            "stale",
            "retryable",
            "unrecognized",
        ] {
            cases.push(json!({"check":"standing","table_read":bit(0),"recorded":bit(1),"same_session":bit(2),"phase":phase}));
            actual.push(json!(format!(
                "{:?}",
                standing(bit(0), bit(1), bit(2), phase)
            )));
        }
    }
    for bits in 0..32 {
        let bit = |i| bits & (1 << i) != 0;
        cases.push(json!({"check":"marked","automated":bit(0),"meta":bit(1),"summary":bit(2),"sidechain":bit(3),"headless":bit(4)}));
        actual.push(json!(marked(bit(0), bit(1), bit(2), bit(3), bit(4))));
    }
    let named: [&[(u8, Standing)]; 7] = [
        &[],
        &[(1, Standing::Claimed)],
        &[(2, Standing::Claimed)],
        &[(1, Standing::Claimed), (2, Standing::Foreign)],
        &[(2, Standing::Uncertain)],
        &[(1, Standing::Unrecorded)],
        &[(1, Standing::Claimed), (1, Standing::Claimed)],
    ];
    let templates: Vec<(bool, bool, usize)> =
        (0..28).map(|n| (n & 1 != 0, n & 2 != 0, n / 4)).collect();
    let mut sequences: Vec<Vec<(bool, bool, usize)>> = Vec::new();
    for first in &templates {
        sequences.push(vec![*first]);
        for second in &templates {
            sequences.push(vec![*first, *second]);
            if !first.1 && !second.1 {
                for third in templates.iter().filter(|third| third.0 && !third.1) {
                    sequences.push(vec![*first, *second, *third]);
                }
            }
        }
    }
    for sequence in sequences {
        cases.push(json!({"check":"rows","rows":sequence.iter().map(|(person, marked, mentions)| json!({
            "person":person,"marked":marked,
            "mentions":named[*mentions].iter().map(|(delivery, standing)| json!({"delivery":delivery,"standing":format!("{standing:?}")})).collect::<Vec<_>>()
        })).collect::<Vec<_>>()}));
        let rows: Vec<Row> = sequence
            .iter()
            .map(|(person, marked, mentions)| Row {
                person: *person,
                marked: *marked,
                mentions: named[*mentions]
                    .iter()
                    .map(|(delivery, standing)| Mention {
                        delivery: delivery.to_string(),
                        standing: *standing,
                    })
                    .collect(),
            })
            .collect();
        actual.push(json!(
            attribute_all(&rows)
                .iter()
                .map(|sender| format!("{sender:?}"))
                .collect::<Vec<_>>()
        ));
    }
    let expected: Vec<Value> =
        crate::test_lean::evaluate_operation("journal", "statement-origin-eval", &cases);
    assert_eq!(actual, expected);
}
