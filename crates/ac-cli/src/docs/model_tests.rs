use super::tests::{adr, parse_frontmatter, root};
use super::*;
use serde_json::json;

#[test]
fn generated_validator_matches_lean_on_documents_and_boundary_mutations() {
    let original = parse_frontmatter(&adr()).unwrap().unwrap();
    let mut corpus = vec![original.clone()];
    let values = [
        Value::Null,
        json!(false),
        json!(0),
        json!(1),
        json!(-1),
        json!(1.0),
        json!(1.5),
        json!(u64::MAX),
        json!(""),
        json!(" \t\r\n"),
        json!("\u{000b}"),
        json!("\u{000c}"),
        json!("café"),
        json!([]),
        json!([""]),
        json!(["source.md"]),
        json!([1]),
        json!({}),
        json!("accepted"),
        json!("proposed"),
        json!("decision"),
    ];
    let paths = ["/status", "/decided_on", "/sources"];
    for path in paths {
        for value in &values {
            let mut doc = original.clone();
            *doc.pointer_mut(path).unwrap() = value.clone();
            corpus.push(doc);
        }
        let mut doc = original.clone();
        let (parent, key) = path.rsplit_once('/').unwrap();
        doc.pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(key);
        corpus.push(doc);
    }
    for status in ["proposed", "accepted", "rejected", "superseded"] {
        let mut doc = original.clone();
        doc["status"] = json!(status);
        doc["sources"] = json!([]);
        corpus.push(doc);
    }
    corpus.extend(values);
    for relations in [
        json!([]),
        Value::Null,
        json!("wrong"),
        json!([{}]),
        json!([{"kind":"depends_on","target":"[B](b.md)","scope":"a"}]),
        json!([{"kind":"unknown","target":null,"scope":" ","revision":4,"extra":true}]),
    ] {
        let mut doc = original.clone();
        doc["relations"] = relations;
        corpus.push(doc);
    }
    for entry in fs::read_dir(root().join("docs/adr")).unwrap() {
        corpus.push(
            parse_frontmatter(&fs::read_to_string(entry.unwrap().path()).unwrap())
                .unwrap()
                .unwrap(),
        );
    }
    for name in [
        "notes.md",
        "a.tar",
        "A.TAR.GZ",
        "tar",
        ".gz",
        "x.tgz.txt",
        "café.zip",
    ] {
        for bytes in [
            json!(0),
            json!(102400),
            json!(102401),
            json!(-1),
            json!("1"),
        ] {
            corpus.push(json!({"name": name, "bytes": bytes}));
        }
    }
    let mut cases: Vec<_> = corpus.into_iter().map(Some).collect();
    cases.push(None);
    let inputs: Vec<_> = cases
        .iter()
        .map(|value| json!({"present":value.is_some(),"value":value}))
        .collect();
    for (name, profile) in [
        ("metadata", Profile::Metadata),
        ("adr", Profile::Adr),
        ("files", Profile::Files),
    ] {
        let expected: Vec<Vec<Value>> =
            crate::test_lean::evaluate_args("docs", &["eval", name], &inputs);
        assert_eq!(cases.len(), expected.len());
        for (doc, rules) in cases.iter().zip(expected) {
            let expected: Vec<_> = rules
                .iter()
                .map(|rule| {
                    Violation::new(
                        rule["id"].as_str().unwrap(),
                        rule["message"].as_str().unwrap(),
                    )
                })
                .collect();
            assert_eq!(
                profile.check(doc.as_ref()),
                expected,
                "profile: {name}, input: {doc:?}"
            );
        }
        eprintln!("Lean/Rust agreement ({name}): {} cases", cases.len());
    }
}
