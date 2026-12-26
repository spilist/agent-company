#[path = "command_test/comments.rs"]
mod comments;
#[path = "command_test/comments_inventory.rs"]
mod comments_inventory;
#[path = "command_test/comment_fixture.rs"]
mod fixture;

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
fn length_base_rejects_growth_and_accepts_shrink() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("docs/design")).unwrap();
    fs::write(dir.path().join("docs/design/placeholder.txt"), "x\n").unwrap();
    let source = dir.path().join("example.rs");
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
    };
    git(&["init"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "Test"]);
    fs::write(&source, "x\n".repeat(600)).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-m", "base"]);
    git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .current_dir(dir.path())
            .args(["docs", "check", "--profile", "files", "--lengths", "docs"])
            .output()
            .unwrap()
    };
    fs::write(&source, "x\n".repeat(601)).unwrap();
    let output = run();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("grows from 600 to 601"));
    git(&["add", "-A"]);
    git(&["commit", "-m", "grow"]);
    assert_eq!(run().status.code(), Some(1));
    fs::write(&source, "x\n".repeat(599)).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-m", "shrink"]);
    assert!(run().status.success());
    fs::write(&source, format!("y\n{}", "x\n".repeat(598))).unwrap();
    assert!(run().status.success());
    fs::write(&source, "x\n".repeat(599)).unwrap();
    let output = run();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("600 -> 599"));
    git(&["mv", "example.rs", "renamed.rs"]);
    let output = run();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("600 -> 599"));
    git(&["mv", "renamed.rs", "example.rs"]);
    fs::write(dir.path().join("new.rs"), "x\n".repeat(501)).unwrap();
    assert_eq!(run().status.code(), Some(1));
    fs::remove_file(dir.path().join("new.rs")).unwrap();
    assert!(run().status.success());
}

#[test]
fn length_without_git_falls_back_to_500() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("docs/design")).unwrap();
    fs::write(dir.path().join("docs/design/placeholder.txt"), "x\n").unwrap();
    let source = dir.path().join("example.rs");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .current_dir(dir.path())
            .args(["docs", "check", "--profile", "files", "--lengths", "docs"])
            .output()
            .unwrap()
    };
    fs::write(&source, "x\n".repeat(600)).unwrap();
    let output = run();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("size facts unavailable"));
    fs::write(&source, "x\n".repeat(500)).unwrap();
    for path in [
        "crates/ac-cli/src/workspace/worker/rotation_generated.rs",
        "web/src/board.generated.ts",
    ] {
        let file = dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "x\n".repeat(501)).unwrap();
    }
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("generated: 1002 lines"));
    for path in ["fake_generated.rs", "web/src/fake.generated.ts"] {
        let file = dir.path().join(path);
        fs::write(&file, "x\n".repeat(501)).unwrap();
        let output = run();
        assert_eq!(output.status.code(), Some(1));
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains(&format!("{path} [file.length]")),
            "{stdout}"
        );
        fs::remove_file(file).unwrap();
    }
}

#[test]
fn source_check_refuses_new_paths_growth_and_reintroduction() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .current_dir(root)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.test"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let write = |file: &str, body: &str| fs::write(root.join(file), body).unwrap();
    git(&["init"]);
    fs::create_dir(root.join("tools")).unwrap();
    fs::create_dir_all(root.join("web/src")).unwrap();
    write("tools/public-exceptions.txt", "");
    fs::create_dir(root.join(".githooks")).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.githooks/pre-push"),
        root.join(".githooks/pre-push"),
    )
    .unwrap();
    let call = "Command::new(\"sh\")";
    write("old.rs", call);
    git(&["add", "."]);
    git(&["commit", "-m", "baseline"]);
    let base = git(&["rev-parse", "HEAD"]);
    let check = |event: &str| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .current_dir(root)
            .env("GITHUB_EVENT_NAME", event)
            .env("GITHUB_EVENT_PATH", root.join("event.json"))
            .args(["docs", "sources"])
            .output()
            .unwrap()
    };
    write(
        "event.json",
        &serde_json::json!({"before":base,"pull_request":{"base":{"sha":base}}}).to_string(),
    );
    assert!(check("push").status.success());
    git(&["mv", "old.rs", "moved.rs"]);
    assert!(check("push").status.success());
    write("moved.rs", &call.repeat(2));
    assert_eq!(check("push").status.code(), Some(1));
    git(&["mv", "moved.rs", "old.rs"]);
    write("old.rs", call);
    write(
        "runner.rs",
        "command(\"sh\").arg(\"-c\"); suite(\"/usr/bin/bash\", false); run(\"sh\", &[]);",
    );
    let helpers = check("pull_request");
    assert_eq!(helpers.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&helpers.stderr).contains("runner.rs\t3\tRust required"));
    write("runner.rs", "command(\"git\");");
    assert!(check("pull_request").status.success());
    write("web/src/+page.ts", "console.log(1)");
    write("probe.service", "[Service]\n  ExecStart=/bin/sh -c true\n");
    write("web/src/tool.mjs", "export default 1");
    write("worker", concat!("#!", "/bin/sh\n"));
    write("offender.py", "");
    write("old.rs", &call.repeat(2));
    let output = check("pull_request");
    assert_eq!(output.status.code(), Some(1));
    for path in [
        "web/src/tool.mjs",
        "web/src/+page.ts",
        "probe.service",
        "worker",
        "offender.py",
        "old.rs",
    ] {
        assert!(String::from_utf8_lossy(&output.stderr).contains(path));
    }
    git(&["add", "."]);
    git(&["commit", "-m", "grow"]);
    for event in ["pull_request", "push"] {
        assert_eq!(check(event).status.code(), Some(1));
    }
    assert_eq!(check("").status.code(), Some(2));
    git(&[
        "rm",
        "web/src/tool.mjs",
        "web/src/+page.ts",
        "probe.service",
        "worker",
        "offender.py",
        "old.rs",
    ]);
    assert!(check("push").status.success());
    git(&["commit", "-am", "retire"]);
    write("old.rs", call);
    assert_eq!(check("push").status.code(), Some(1));
}

#[test]
fn company_describe_reads_the_named_file_and_refuses_an_unknown_member() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = fs::read_to_string(root.join("docs/Company Vocabulary.yaml")).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("Company.yaml");
    let describe = |text: &str| {
        fs::write(&file, text).unwrap();
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["company", "describe", "--json"])
            .arg(&file)
            .output()
            .unwrap()
    };
    let shown = |text: &str| -> Value {
        let output = describe(text);
        assert!(output.status.success());
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let label = "<img src=x> & \"changed\"";
    let changed = source
        .replacen("label: Operations officer", &format!("label: '{label}'"), 1)
        .replacen(
            "\nviews:\n",
            "\n- source: commander\n  target: main\n  label: new source relation\nviews:\n",
            1,
        );
    let (before, after) = (shown(&source), shown(&changed));
    assert_ne!(before["sha256"], after["sha256"]);
    assert_eq!(after["catalogue"]["concepts"]["main"]["label"], label);
    let labels = |shown: &Value, part: &str| -> Vec<String> {
        let rows = shown["views"][0][part].as_array().unwrap();
        rows.iter()
            .map(|row| row["label"].as_str().unwrap().to_owned())
            .collect()
    };
    let (mut nodes, mut edges) = (labels(&before, "nodes"), labels(&before, "edges"));
    assert_eq!(
        nodes
            .iter()
            .filter(|name| *name == "Operations officer")
            .count(),
        1
    );
    for name in nodes
        .iter_mut()
        .filter(|name| *name == "Operations officer")
    {
        *name = label.to_owned();
    }
    edges.push("new source relation".to_owned());
    assert_eq!(labels(&after, "nodes"), nodes);
    assert_eq!(labels(&after, "edges"), edges);
    let refused = describe(&source.replacen("  - commander\n", "  - commander\n  - unknown\n", 1));
    assert!(!refused.status.success() && refused.stdout.is_empty());
}
