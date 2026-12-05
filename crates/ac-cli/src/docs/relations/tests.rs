use super::*;
use std::{
    collections::BTreeSet,
    io::Write,
    process::{Command, Stdio},
};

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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut child = Command::new(root.join("crates/ac-cli/src/docs/spec/.lake/build/bin/docspec"))
        .arg("eval-relations")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&corpus).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reference: Vec<Vec<RelationEdge>> = serde_json::from_slice(&output.stdout).unwrap();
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

#[test]
fn both_authoring_forms_retain_location_and_code_examples_remain_examples() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(root.join("Target Page.md"), "Target.\n").unwrap();
    fs::write(root.join("Metadata.md"), "---\nrelations:\n  - kind: depends_on\n    target: '[Target](<Target Page.md>)'\n    scope: controller\n---\n\nMetadata source.\n").unwrap();
    let body = "An ordinary page.\n\n[B][target]{rel=\"supports\" scope=\"evidence\" revision=\"old\"}.\n\n[target]: Target%20Page.md#section\n\n`[B](missing.md){rel=\"unknown\"}`\n\n```md\n[B](missing.md){rel=\"unknown\"}\n```\n\n![Image](missing.png){rel=\"unknown\"}\n\n![Alt [B](missing.md){rel=\"unknown\"}](missing.png)\n\n[Navigation](<Target Page.md>)\n";
    fs::write(root.join("Body.md"), body).unwrap();
    let graph = build(&[root.to_owned()]).unwrap();
    assert!(graph.errors.is_empty(), "{:?}", graph.errors);
    assert_eq!(graph.declarations.len(), 2);
    let link = graph
        .declarations
        .iter()
        .find(|item| item.origin.surface == "link")
        .unwrap();
    assert_eq!(link.origin.line, 3);
    assert_eq!(
        &body[link.origin.byte_start..link.origin.byte_end],
        "[B][target]{rel=\"supports\" scope=\"evidence\" revision=\"old\"}"
    );
    assert_eq!(
        link.edge.target.path,
        root.join("Target Page.md").canonicalize().unwrap()
    );
    assert_eq!(link.edge.target.fragment.as_deref(), Some("section"));
    assert_eq!(link.edge.target.revision.as_deref(), Some("old"));
    assert!(
        graph
            .declarations
            .iter()
            .any(|item| item.origin.pointer.as_deref() == Some("/relations/0"))
    );
    assert_eq!(graph.derived.len(), 2);
    let inverse = graph
        .derived
        .iter()
        .find(|item| item.edge.kind == "supported_by")
        .unwrap();
    assert_eq!(inverse.edge.source, link.edge.target);
    assert_eq!(inverse.via, [link.id]);
}

#[test]
fn invalid_declarations_and_cycles_withhold_inference() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(root.join("Target.md"), "Target.\n").unwrap();
    let input = root.join("Input.md");
    let cases = [
        ("---\nrelations: text\n---\nBody.\n", "relation.list"),
        (
            "---\nrelations:\n  - kind: depends_on\n    target: Target.md\n    scope: a\n---\nBody.\n",
            "relation.target",
        ),
        (
            "[B](Target.md){rel=\"unknown\" scope=\"a\"}",
            "relation.kind",
        ),
        ("[B](Target.md){rel=\"depends_on\"}", "relation.scope"),
        (
            "[B](Target.md){rel=\"depends_on\" scope=\"a\" extra=\"bad\"}",
            "relation.fields",
        ),
        (
            "[B](Target.md){rel=\"depends_on\" rel=\"supports\" scope=\"a\"}",
            "relation.attributes",
        ),
        (
            "[B](Target.md){rel=\"depends_on\" scope=\"a\"",
            "relation.attributes",
        ),
        (
            "[B](missing.md){rel=\"depends_on\" scope=\"a\"}",
            "relation.endpoint",
        ),
        (
            "[B](https://example.com){rel=\"depends_on\" scope=\"a\"}",
            "relation.endpoint",
        ),
        (
            "[B](Target.md){rel=\"depends_on\" scope=\"a\" target=\"other.md\"}",
            "relation.attributes",
        ),
        (
            "[B](Input.md){rel=\"depends_on\" scope=\"a\"}",
            "relation.cycle",
        ),
        (
            "---\nrelations:\n  - kind: depends_on\n    target: '[B](Target.md)'\n    scope: a\n---\n\n[B](Target.md){rel=\"depends_on\" scope=\"a\"}",
            "relation.duplicate",
        ),
    ];
    for (text, rule) in cases {
        fs::write(&input, text).unwrap();
        let graph = build(&[root.to_owned()]).unwrap();
        assert!(
            graph
                .errors
                .iter()
                .any(|error| error.violation.rule == rule),
            "{text}: {:?}",
            graph.errors
        );
        assert!(graph.derived.is_empty());
    }
    fs::write(&input, "[B](Target.md){rel=\"depends_on\" scope=\"a\"}").unwrap();
    fs::write(
        root.join("Target.md"),
        "[A](Input.md){rel=\"depends_on\" scope=\"a\"}",
    )
    .unwrap();
    let graph = build(&[root.to_owned()]).unwrap();
    assert!(
        graph
            .errors
            .iter()
            .any(|error| error.violation.rule == "relation.cycle" && error.via.len() == 2)
    );
    assert!(graph.derived.is_empty());
    fs::write(
        root.join("Target.md"),
        "[A](Input.md){rel=\"depends_on\" scope=\"other\"}",
    )
    .unwrap();
    assert!(build(&[root.to_owned()]).unwrap().errors.is_empty());
}
