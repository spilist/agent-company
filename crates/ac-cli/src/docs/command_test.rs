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
