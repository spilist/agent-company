use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
fn command_reports_success_invalid_documents_and_unavailable_input_distinctly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["docs", "check", "--profile", "adr", "--json"])
        .arg(root.join("docs/adr"))
        .output()
        .unwrap();
    assert!(output.status.success());
    let reports: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!reports.is_empty());
    assert!(
        reports
            .iter()
            .all(|report| report["errors"] == serde_json::json!([]))
    );

    let directory = tempfile::tempdir().unwrap();
    let invalid = directory.path().join("invalid.md");
    fs::write(&invalid, "# Missing frontmatter\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["docs", "check", "--profile", "adr", "--json"])
        .arg(&invalid)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let reports: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reports[0]["errors"][0]["rule"], "adr.frontmatter");

    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["docs", "check", "--json"])
        .arg(&invalid)
        .output()
        .unwrap();
    assert!(output.status.success());
    let reports: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reports[0]["errors"], serde_json::json!([]));

    for malformed in [
        "---\nvalue: [\n---\n",
        "---\nvalue: one\nvalue: two\n---\n",
        "---\n[]\n---\n",
    ] {
        fs::write(&invalid, malformed).unwrap();
        for profile in ["metadata", "adr"] {
            let output = Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["docs", "check", "--profile", profile, "--json"])
                .arg(&invalid)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1));
        }
    }

    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["docs", "check"])
        .arg(directory.path().join("missing.md"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!output.stderr.is_empty());
}

#[test]
fn graph_command_explains_real_claims_and_withholds_inference_after_a_cycle() {
    let directory = tempfile::tempdir().unwrap();
    for (name, text) in [
        (
            "A.md",
            "A requires [B](B.md){rel=\"depends_on\" scope=\"runtime\"}.\n",
        ),
        (
            "B.md",
            "B requires [C](C.md){rel=\"depends_on\" scope=\"runtime\"}.\n",
        ),
        ("C.md", "C.\n"),
    ] {
        fs::write(directory.path().join(name), text).unwrap();
    }
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["docs", "graph", "--json"])
            .arg(directory.path())
            .output()
            .unwrap()
    };
    let output = run();
    assert!(output.status.success());
    let graph: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(graph["declarations"].as_array().unwrap().len(), 2);
    assert!(graph["derived"].as_array().unwrap().iter().any(|edge| {
        edge["edge"]["kind"] == "depends_on"
            && edge["via"] == serde_json::json!([0, 1])
            && edge["edge"]["source"]["path"]
                .as_str()
                .unwrap()
                .ends_with("A.md")
            && edge["edge"]["target"]["path"]
                .as_str()
                .unwrap()
                .ends_with("C.md")
    }));
    fs::write(
        directory.path().join("C.md"),
        "C requires [A](A.md){rel=\"depends_on\" scope=\"runtime\"}.\n",
    )
    .unwrap();
    let output = run();
    assert_eq!(output.status.code(), Some(1));
    let graph: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(graph["derived"], serde_json::json!([]));
    assert!(
        graph["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|error| error["rule"] == "relation.cycle")
    );
}

#[test]
fn design_profile_requires_a_marked_admitted_note_or_a_live_baseline_entry() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let check = |path: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["docs", "check", "--profile", "design", "--json"])
            .arg(path)
            .output()
            .unwrap();
        let reports: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
        let messages: Vec<String> = reports
            .iter()
            .flat_map(|report| report["errors"].as_array().unwrap())
            .map(|error| {
                assert_eq!(error["rule"], "design.admission");
                error["message"].as_str().unwrap().to_owned()
            })
            .collect();
        (output.status.code(), messages)
    };
    assert_eq!(check(&root.join("docs/design")), (Some(0), Vec::new()));

    let directory = tempfile::tempdir().unwrap();
    let note = directory.path().join("Note.md");
    let template = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["docs", "template", "design"])
        .output()
        .unwrap();
    assert!(template.status.success());
    fs::write(&note, &template.stdout).unwrap();
    assert_eq!(check(directory.path()).0, Some(1));

    let valid = fs::read_to_string(root.join("docs/design/Design Template.md")).unwrap();
    fs::write(&note, &valid).unwrap();
    fs::create_dir(directory.path().join("qualification")).unwrap();
    fs::write(
        directory.path().join("qualification/Record.md"),
        "Record.\n",
    )
    .unwrap();
    assert_eq!(check(directory.path()), (Some(0), Vec::new()));

    let section = "## Smaller alternative";
    fs::write(&note, valid.replace(section, "## Other")).unwrap();
    let (status, messages) = check(directory.path());
    assert_eq!(status, Some(1));
    assert!(messages[0].starts_with("Smaller alternative must"));

    let unmarked = valid.replace("profile: design", "profile: other");
    fs::write(&note, &unmarked).unwrap();
    let (status, messages) = check(directory.path());
    assert_eq!(status, Some(1));
    assert!(messages[0].starts_with("A note directly in the design directory must"));

    let baseline = directory.path().join("design-baseline.txt");
    fs::write(&baseline, "Note.md\n").unwrap();
    assert_eq!(check(directory.path()), (Some(0), Vec::new()));
    for stale in ["Note.md\nGone.md\n", "Note.md\n"] {
        fs::write(&baseline, stale).unwrap();
        let (status, messages) = check(directory.path());
        assert_eq!(status, Some(1));
        assert!(messages[0].starts_with("A design-baseline.txt entry must"));
        fs::write(&note, &valid).unwrap();
    }
}

#[test]
fn length_baseline_rejects_growth_and_accepts_recorded_shrink() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("docs/design")).unwrap();
    let baseline = dir.path().join("docs/design/length-baseline.txt");
    let source = dir.path().join("example.rs");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .current_dir(dir.path())
            .args(["docs", "check", "--profile", "files", "--lengths", "docs"])
            .output()
            .unwrap()
    };
    fs::write(&baseline, "501 example.rs\n").unwrap();
    fs::write(&source, "x\n".repeat(502)).unwrap();
    assert_eq!(run().status.code(), Some(1));
    fs::write(&source, "x\n".repeat(500)).unwrap();
    assert_eq!(run().status.code(), Some(1));
    fs::write(&baseline, "").unwrap();
    assert!(run().status.success());
}
