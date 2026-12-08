use super::*;
use serde_json::json;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn adr() -> String {
    fs::read_to_string(root().join("docs/adr/State Ownership.md")).unwrap()
}

fn parse_frontmatter(markdown: &str) -> Result<Option<Value>, String> {
    crate::frontmatter::parse(markdown).map(|(metadata, _)| metadata)
}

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

#[test]
fn markdown_and_yaml_boundary_preserves_values_and_rejects_ambiguous_input() {
    let original = adr();
    let expected = parse_frontmatter(&original).unwrap();
    let windows = format!("\u{feff}{}", original.replace('\n', "\r\n"));
    assert_eq!(parse_frontmatter(&windows).unwrap(), expected);
    assert_eq!(parse_frontmatter("No frontmatter.\n").unwrap(), None);
    assert!(parse_frontmatter("---\nstatus: unfinished").is_err());
    assert!(parse_frontmatter("---\nstatus: first\nstatus: second\n---\n").is_err());
    assert!(parse_frontmatter("---\nstatus: [broken\n---\n").is_err());
    assert_eq!(
        parse_frontmatter("---\nstatus: proposed\n---\nbody\n---\n").unwrap(),
        Some(json!({"status": "proposed"}))
    );
    for source in [
        "---\nnull\n---\n",
        "---\n[]\n---\n",
        "---\ntext\n---\n",
        "---\n---\n",
    ] {
        let value = parse_frontmatter(source).unwrap();
        assert!(value.is_some());
        assert_eq!(
            Profile::Metadata.check(value.as_ref())[0].rule,
            "document.mapping"
        );
    }
    let (_, body) =
        crate::frontmatter::parse::<Value>("\u{feff}---\r\nstatus: proposed\r\n---\r\nBody\r\n")
            .unwrap();
    assert_eq!(body, "Body\r\n");
}

#[test]
fn input_selection_rejects_empty_sets_and_deduplicates_paths() {
    let directory = tempfile::tempdir().unwrap();
    assert!(check_paths(&[directory.path().to_owned()], Profile::Adr).is_err());
    fs::write(directory.path().join("one.md"), adr()).unwrap();
    fs::write(directory.path().join("two.md"), adr()).unwrap();
    fs::create_dir(directory.path().join(".hidden")).unwrap();
    fs::write(directory.path().join(".hidden/invalid.md"), "---\nunclosed").unwrap();
    let reports = check_paths(&[directory.path().to_owned()], Profile::Adr).unwrap();
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|report| report.errors.is_empty()));
    fs::write(directory.path().join("subject.tar.gz"), "small").unwrap();
    fs::write(directory.path().join("large.json"), vec![b' '; 102401]).unwrap();
    assert_eq!(
        check_paths(&[directory.path().to_owned()], Profile::Adr)
            .unwrap()
            .len(),
        2
    );
    let refused: Vec<_> = check_paths(&[directory.path().to_owned()], Profile::Files)
        .unwrap()
        .into_iter()
        .flat_map(|report| report.errors)
        .map(|error| error.rule)
        .collect();
    assert_eq!(refused, ["file.size", "file.archive"]);
    let one = directory.path().join("one.md");
    assert_eq!(
        check_paths(&[one.clone(), one], Profile::Adr)
            .unwrap()
            .len(),
        1
    );
}
