use super::tests::{adr, parse_frontmatter, root};
use super::*;
use serde_json::json;

#[test]
fn generated_validator_matches_lean_on_documents_and_boundary_mutations() {
    let ir: Value = crate::test_lean::evaluate_args("docs", &["ir"], &());
    let rules = ir["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["rules"].as_array().unwrap());
    let shape = |id: &str| &rules.clone().find(|r| r["id"] == id).unwrap()["check"];
    let original = parse_frontmatter(&adr()).unwrap().unwrap();
    let mut corpus = vec![original.clone()];
    // Keep numbers on the Rust side. Lean's JSON printer writes 1.0 as 1.
    let mut values = vec![Value::Null, json!(false), json!({})];
    values.extend([0, 1, -1].map(Value::from));
    values.extend([json!(1.0), json!(1.5), json!(u64::MAX)]);
    values.extend(["", " \t\r\n", "\u{000b}", "\u{000c}", "café", "decision"].map(Value::from));
    values.extend([json!([]), json!([""]), json!(["source.md"]), json!([1])]);
    let statuses = shape("adr.status")["values"].as_array().unwrap();
    values.extend_from_slice(statuses);
    for key in ["status", "decided_on", "sources"] {
        let mut missing = original.clone();
        missing.as_object_mut().unwrap().remove(key).unwrap();
        corpus.push(missing);
        for value in &values {
            let mut doc = original.clone();
            doc[key] = value.clone();
            corpus.push(doc);
        }
    }
    for status in statuses {
        let mut doc = original.clone();
        doc["status"] = status.clone();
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
    let limit = shape("file.size")["limit"].as_u64().unwrap();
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
            json!(limit),
            json!(limit + 1),
            json!(-1),
            json!("1"),
            json!(1.0),
        ] {
            corpus.push(json!({"name":name,"bytes":bytes}));
        }
    }
    for suffix in shape("file.archive")["suffixes"].as_array().unwrap() {
        let name = format!("a{}", suffix.as_str().unwrap().to_ascii_uppercase());
        corpus.push(json!({"name":name,"bytes":limit}));
    }
    let expected: Vec<(String, Vec<Value>)> =
        crate::test_lean::evaluate_args("docs", &["eval"], &corpus);
    let cases: Vec<_> = corpus.iter().map(Some).chain([None]).collect();
    assert_eq!(expected.len(), 3);
    for (name, profile) in [
        ("metadata", Profile::Metadata),
        ("adr", Profile::Adr),
        ("files", Profile::Files),
    ] {
        let (_, failures) = expected.iter().find(|(id, _)| id == name).unwrap();
        assert_eq!(cases.len(), failures.len());
        for (doc, errors) in cases.iter().zip(failures) {
            assert_eq!(&json!(profile.check(*doc)), errors, "{name}: {doc:?}");
        }
    }
}
