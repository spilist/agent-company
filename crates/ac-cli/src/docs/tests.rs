use super::*;
use serde_json::json;

pub(super) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

pub(super) fn adr() -> String {
    fs::read_to_string(root().join("docs/adr/State Ownership.md")).unwrap()
}

pub(super) fn parse_frontmatter(markdown: &str) -> Result<Option<Value>, String> {
    crate::frontmatter::parse(markdown).map(|(metadata, _)| metadata)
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

#[test]
fn the_document_contract_lists_every_counted_tool_directive() {
    let contract =
        fs::read_to_string(root().join("crates/ac-cli/src/docs/Document Contract.md")).unwrap();
    let (_, listed) = contract
        .lines()
        .find_map(|line| line.split_once("one of these tool directives: "))
        .unwrap();
    let named: std::collections::BTreeSet<&str> = listed.split('`').skip(1).step_by(2).collect();
    let counted = generated::comment_directives();
    assert_eq!(named, counted.iter().map(String::as_str).collect());
}
