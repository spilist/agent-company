use super::*;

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
    fs::write(&input, "[B](Input.md){rel=\"supports\" scope=\"a\"}").unwrap();
    assert!(build(&[root.to_owned()]).unwrap().errors.is_empty());
}
