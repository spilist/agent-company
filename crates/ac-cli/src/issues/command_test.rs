#![cfg(unix)]

use std::{fs, process::Command};

#[test]
fn generated_template_is_a_usable_draft_and_rejects_its_empty_title() {
    let root = tempfile::tempdir().unwrap();
    let draft = root.path().join("draft.md");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .arg("issues")
            .args(args)
            .output()
            .unwrap()
    };
    let template = run(&["template", "design"]);
    assert!(template.status.success());
    fs::write(&draft, template.stdout).unwrap();
    let checked = run(&["check", draft.to_str().unwrap()]);
    assert_eq!(checked.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&checked.stdout).contains("title must"));
}
