use super::*;
use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn reference() -> Command {
    Command::new(root().join("crates/ac-cli/src/docs/spec/.lake/build/bin/docspec"))
}

fn adr() -> String {
    fs::read_to_string(root().join("docs/adr/0001-state-ownership.md")).unwrap()
}

#[test]
fn generated_validator_matches_lean_on_documents_and_boundary_mutations() {
    let original = parse_frontmatter(&adr()).unwrap();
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
        json!("한글"),
        json!([]),
        json!([""]),
        json!(["source.md"]),
        json!([1]),
        json!({}),
        json!("accepted"),
        json!("proposed"),
        json!("decision"),
    ];
    let paths = [
        "/schema",
        "/id",
        "/kind",
        "/title",
        "/revision",
        "/sources",
        "/decision",
        "/decision/status",
        "/decision/decided_on",
        "/decision/supersedes",
    ];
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
    for kind in ["guide", "decision"] {
        for status in ["proposed", "accepted", "rejected", "superseded"] {
            let mut doc = original.clone();
            doc["kind"] = json!(kind);
            doc["decision"]["status"] = json!(status);
            doc["sources"] = json!([]);
            corpus.push(doc);
        }
    }
    for entry in fs::read_dir(root().join("docs/adr")).unwrap() {
        corpus
            .push(parse_frontmatter(&fs::read_to_string(entry.unwrap().path()).unwrap()).unwrap());
    }
    let mut child = reference()
        .arg("eval")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("build the Lean reference with make formal before cargo test");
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
    let expected: Vec<Vec<Value>> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(corpus.len(), expected.len());
    for (doc, rules) in corpus.iter().zip(expected) {
        let expected: Vec<_> = rules
            .iter()
            .map(|rule| {
                Violation::new(
                    rule["id"].as_str().unwrap(),
                    rule["message"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(generated::check(doc), expected, "input: {doc}");
    }
    eprintln!("Lean/Rust agreement: {} cases", corpus.len());
}

#[test]
fn accepted_decision_requires_sources_but_proposal_can_be_unadopted() {
    let mut doc = parse_frontmatter(&adr()).unwrap();
    assert!(generated::check(&doc).is_empty());
    doc["sources"] = json!([]);
    let failures: Vec<_> = generated::check(&doc)
        .into_iter()
        .map(|error| error.rule)
        .collect();
    assert_eq!(failures, ["decision.accepted-sources"]);
    doc["decision"]["status"] = json!("proposed");
    assert!(generated::check(&doc).is_empty());
}

#[test]
fn markdown_and_yaml_boundary_preserves_values_and_rejects_ambiguous_input() {
    let original = adr();
    let expected = parse_frontmatter(&original).unwrap();
    let windows = format!("\u{feff}{}", original.replace('\n', "\r\n"));
    assert_eq!(parse_frontmatter(&windows).unwrap(), expected);
    assert!(parse_frontmatter("# no frontmatter").is_err());
    assert!(parse_frontmatter("---\nid: unfinished").is_err());
    assert!(parse_frontmatter("---\nid: first\nid: second\n---\n").is_err());
    assert!(parse_frontmatter("---\nid: [broken\n---\n").is_err());
    assert_eq!(
        parse_frontmatter("---\nid: example\n---\nbody\n---\n").unwrap(),
        json!({"id": "example"})
    );
}

#[test]
fn selected_documents_have_unique_ids_and_selection_cannot_be_empty() {
    let directory = tempfile::tempdir().unwrap();
    assert!(check_paths(&[directory.path().to_owned()]).is_err());
    fs::write(directory.path().join("one.md"), adr()).unwrap();
    fs::write(directory.path().join("two.md"), adr()).unwrap();
    let reports = check_paths(&[directory.path().to_owned()]).unwrap();
    assert!(reports[0].errors.is_empty());
    assert_eq!(reports[1].errors[0].rule, "document.unique-id");
    let one = directory.path().join("one.md");
    assert_eq!(check_paths(&[one.clone(), one]).unwrap().len(), 1);
}

#[test]
fn generated_artifacts_match_the_current_formal_source() {
    let output = reference()
        .arg("check-generated")
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
