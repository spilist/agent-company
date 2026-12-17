use super::*;
use std::collections::BTreeSet;

#[test]
fn generated_inference_matches_lean_and_every_result_retains_its_declarations() {
    let cases: Vec<Value> = crate::test_lean::evaluate_operation("docs", "relation-cases", &());
    assert_eq!(cases.len(), 219);
    for raw in cases {
        let (base, expected): (Vec<RelationEdge>, Vec<RelationEdge>) =
            serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value((&base, &expected)).unwrap(), raw);
        let output = inferred(&closure(&base));
        assert_eq!(
            output
                .iter()
                .map(|result| result.edge.clone())
                .collect::<BTreeSet<_>>(),
            expected.into_iter().collect(),
            "{base:?}"
        );
        for result in output {
            assert!(!result.via.is_empty());
            let mut reconstructed = base[result.via[0]].clone();
            for index in &result.via[1..] {
                let next = &base[*index];
                assert_eq!(reconstructed.target, next.source);
                assert_eq!(reconstructed.scope, next.scope);
                assert_eq!(reconstructed.kind, next.kind);
                reconstructed.target = next.target.clone();
            }
            if result.inverse {
                std::mem::swap(&mut reconstructed.source, &mut reconstructed.target);
                reconstructed.kind =
                    generated::kind_inverse(generated::policy(&reconstructed.kind).unwrap());
            }
            assert_eq!(reconstructed, result.edge);
        }
    }
}
