#![cfg(unix)]

use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output},
};

struct Fixture {
    root: tempfile::TempDir,
    draft: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let fake = root.path().join("gh");
        fs::write(
            &fake,
            r##"#!/usr/bin/env python3
import json, os, pathlib, sys
root = pathlib.Path(os.environ['AC_GITHUB_FIXTURE'])
method = sys.argv[sys.argv.index('--method') + 1]
with (root / 'calls').open('a') as calls: calls.write(method + '\n')
remote = root / 'remote.json'
if method == 'GET':
    result = json.loads(remote.read_text())
else:
    request = json.load(sys.stdin)
    result = dict(request, number=42, html_url='https://github.com/example/project/issues/42')
    result['labels'] = [{'name': name} for name in request['labels']]
    remote.write_text(json.dumps(result))
    if os.environ.get('AC_LOST_REPLY'): sys.exit(1)
print(json.dumps(result))
"##,
        )
        .unwrap();
        fs::set_permissions(fake, fs::Permissions::from_mode(0o700)).unwrap();
        let draft = root.path().join("draft.md");
        Self { root, draft }
    }

    fn write(&self, key: &str, title: &str, labels: &[&str], expected: Option<&str>) {
        let metadata = json!({"key":key,"title":title,"labels":labels,"expected":expected});
        fs::write(&self.draft, format!("---\n{}\n---\n\nMake verification repeatable.\n\n## Evidence\n\nThe current gate runs locally.\n\n## Scope\n\nUse the same command in CI.\n\n## Acceptance\n\nAn invalid generated file must fail CI.\n", metadata)).unwrap();
    }

    fn run(&self, args: &[&str], lost: bool) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .arg("issues")
            .args(args)
            .env("AC_GITHUB_FIXTURE", self.root.path());
        let path = std::env::join_paths(
            std::iter::once(self.root.path().to_path_buf())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        command.env("PATH", path);
        if lost {
            command.env("AC_LOST_REPLY", "1");
        }
        command.output().unwrap()
    }

    fn submit(&self, update: bool, lost: bool) -> Output {
        let store = self.root.path().join("store");
        let mut args = vec![
            if update { "update" } else { "create" },
            store.to_str().unwrap(),
            "example/project",
        ];
        if update {
            args.push("42");
        }
        args.push(self.draft.to_str().unwrap());
        self.run(&args, lost)
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.root.path().join("calls")).unwrap_or_default()
    }
}

fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn cli_applies_one_gate_to_creation_body_edits_and_design_label_changes() {
    let f = Fixture::new();
    f.write("ci", "Repeatable verification", &["design"], None);
    assert!(!f.submit(false, false).status.success());
    assert_eq!(f.calls(), "");
    f.write("ci", "Repeatable verification", &[], None);
    let first = success(f.submit(false, false));
    assert_eq!(first["number"], 42);
    assert_eq!(success(f.submit(false, false)), first);
    assert_eq!(f.calls(), "POST\n");
    f.write("ci", "Changed intent", &[], None);
    assert!(!f.submit(false, false).status.success());
    assert_eq!(f.calls(), "POST\n");
    f.write(
        "add-design",
        "Repeatable verification",
        &["design"],
        first["fingerprint"].as_str(),
    );
    assert!(!f.submit(true, false).status.success());
    assert_eq!(f.calls(), "POST\n");
    f.write("edit", "Repeatable verification in CI", &[], Some("stale"));
    assert!(!f.submit(true, false).status.success());
    assert_eq!(f.calls(), "POST\nGET\n");
    f.write(
        "edit",
        "Repeatable verification in CI",
        &[],
        first["fingerprint"].as_str(),
    );
    let edited = success(f.submit(true, false));
    assert_ne!(edited["fingerprint"], first["fingerprint"]);
    assert_eq!(success(f.submit(true, false)), edited);
    assert_eq!(f.calls(), "POST\nGET\nGET\nPATCH\n");
}

#[test]
fn lost_provider_reply_stays_unknown_until_exact_issue_reconciliation() {
    let f = Fixture::new();
    f.write("lost", "Recover receipt", &[], None);
    assert!(!f.submit(false, true).status.success());
    assert!(!f.submit(false, false).status.success());
    assert_eq!(f.calls(), "POST\n");
    let store = f.root.path().join("store");
    let receipt = success(f.run(
        &[
            "reconcile",
            store.to_str().unwrap(),
            "example/project",
            "lost",
            "42",
        ],
        false,
    ));
    assert_eq!(success(f.submit(false, false)), receipt);
    assert_eq!(f.calls(), "POST\nGET\n");
    let remote = f.root.path().join("remote.json");
    let mut issue: Value = serde_json::from_slice(&fs::read(&remote).unwrap()).unwrap();
    issue["body"] = "another write".into();
    fs::write(remote, serde_json::to_vec(&issue).unwrap()).unwrap();
    assert!(
        !f.run(
            &[
                "reconcile",
                store.to_str().unwrap(),
                "example/project",
                "lost",
                "42"
            ],
            false
        )
        .status
        .success()
    );
}

#[test]
fn generated_template_is_a_usable_draft_and_rejects_its_empty_title() {
    let f = Fixture::new();
    let template = f.run(&["template", "design"], false);
    assert!(template.status.success());
    fs::write(&f.draft, template.stdout).unwrap();
    let checked = f.run(&["check", f.draft.to_str().unwrap()], false);
    assert_eq!(checked.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&checked.stdout).contains("title must"));
    assert_eq!(f.calls(), "");
}

#[test]
fn concurrent_processes_submit_one_external_create_for_one_write_identity() {
    let f = Fixture::new();
    f.write("one-create", "One intended issue", &[], None);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..6)
            .map(|_| scope.spawn(|| f.submit(false, false)))
            .collect();
        assert!(
            workers
                .into_iter()
                .map(|w| w.join().unwrap())
                .any(|output| output.status.success())
        );
    });
    let receipt = success(f.submit(false, false));
    assert_eq!(receipt["number"], 42);
    let store = f.root.path().join("store");
    assert_eq!(
        success(f.run(
            &[
                "create",
                store.to_str().unwrap(),
                "Example/Project",
                f.draft.to_str().unwrap()
            ],
            false
        )),
        receipt
    );
    assert_eq!(f.calls(), "POST\n");
}
