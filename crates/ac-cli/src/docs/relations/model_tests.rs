use super::*;
use std::collections::BTreeSet;

#[test]
fn generated_inference_matches_lean_and_every_result_retains_its_declarations() {
    let node = |name: &str| Endpoint {
        path: name.into(),
        fragment: None,
        revision: None,
    };
    let mut corpus = Vec::new();
    for pattern in 0..216 {
        let mut choices = pattern;
        let mut graph = Vec::new();
        for (source, target) in [("a", "b"), ("b", "c"), ("c", "a")] {
            let choice = choices % 6;
            choices /= 6;
            if choice != 0 {
                graph.push(RelationEdge {
                    source: node(source),
                    target: node(target),
                    kind: [
                        "",
                        "depends_on",
                        "refines",
                        "supports",
                        "depends_on",
                        "supersedes",
                    ][choice]
                        .into(),
                    scope: if choice == 4 { "other" } else { "context" }.into(),
                });
            }
        }
        corpus.push(graph);
    }
    let chain: Vec<_> = [("a", "b"), ("b", "c"), ("c", "d"), ("d", "e")]
        .into_iter()
        .map(|(source, target)| RelationEdge {
            source: node(source),
            target: node(target),
            kind: "depends_on".into(),
            scope: "context".into(),
        })
        .collect();
    corpus.push(chain.clone());
    let mut versioned = chain.clone();
    versioned[0].target.revision = Some("revision-one".into());
    corpus.push(versioned);
    let mut fragment = chain;
    fragment[0].target.fragment = Some("a-section".into());
    corpus.push(fragment);
    let reference: Vec<Vec<RelationEdge>> =
        crate::test_lean::evaluate_operation("docs", "eval-relations", &corpus);
    assert_eq!(corpus.len(), reference.len());
    for (base, expected) in corpus.iter().zip(reference) {
        let output = inferred(&closure(base));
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
                reconstructed.kind = generated::relation_policy(&reconstructed.kind)
                    .unwrap()
                    .0
                    .into();
            }
            assert_eq!(reconstructed, result.edge);
        }
    }
}
