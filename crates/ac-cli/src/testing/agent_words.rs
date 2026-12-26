use std::{fs, path::Path};

const PERSISTED: [(&str, &str); 3] = [
    ("src/conversations/context_hook.rs", "codex-inputs.sqlite3"),
    ("src/conversations/context_hook.rs", "default 'codex'"),
    (
        "src/workspace/fixtures/schema3.json",
        r#"\"engine\":\"codex\""#,
    ),
];

const ADAPTERS: [&str; 8] = [
    "account", "claude", "codex", "lib", "limit", "trust", "usage", "worker",
];

fn adapter(name: &str) -> bool {
    let module = name.strip_prefix("crates/ac-agents/src/");
    let module = module.and_then(|file| file.split(['/', '.']).next());
    module.is_some_and(|module| ADAPTERS.contains(&module))
}

fn walk(folder: &Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with(".lake") {
            walk(&path, files);
        } else if path.is_file() {
            files.push(path);
        }
    }
}

fn test_file(name: &str) -> bool {
    let test = |part: &str| {
        let stem = part.trim_end_matches(".rs");
        let named =
            stem.starts_with("test_") || stem.ends_with("_test") || stem.ends_with("_tests");
        named || matches!(stem, "tests" | "testing")
    };
    name.ends_with(".rs") && name.split('/').any(test)
}

fn named(name: &str, text: &str) -> (Vec<usize>, Vec<usize>) {
    let (mut lines, mut used) = (Vec::new(), Vec::new());
    for (index, line) in text.lines().enumerate() {
        let mut line = line.to_lowercase();
        for (entry, (file, persisted)) in PERSISTED.iter().enumerate() {
            if name.strip_prefix("crates/ac-cli/") == Some(file) && line.contains(persisted) {
                line = line.replace(persisted, "");
                used.push(entry);
            }
        }
        if ac_agents::ids().any(|id| line.contains(id)) {
            lines.push(index + 1);
        }
    }
    (lines, used)
}

#[test]
fn core_names_no_agent_outside_persisted_names() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for core in ["crates", "web/src", "deploy"] {
        walk(&root.join(core), &mut files);
    }
    let (mut found, mut used) = (Vec::new(), Vec::new());
    for path in files {
        let name = path.strip_prefix(&root).unwrap().to_string_lossy();
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if !adapter(&name) && !test_file(&name) && !name.ends_with(".md") {
            let (lines, entries) = named(&name, &text);
            found.extend(lines.iter().map(|line| format!("{name}:{line}")));
            used.extend(entries);
        }
    }
    assert!(found.is_empty(), "core names an agent at {found:?}");
    used.sort();
    used.dedup();
    assert_eq!(used, [0, 1, 2], "remove the stale entry");
}

#[test]
fn a_persisted_name_is_allowed_only_as_itself_in_its_own_file_and_only_test_files_are_skipped() {
    let hook = "crates/ac-cli/src/conversations/context_hook.rs";
    let line = "const STORE: &str = \"codex-inputs.sqlite3\";\n";
    assert_eq!(named(hook, line), (vec![], vec![0]));
    assert_eq!(named("web/src/conversations/context_hook.rs", line).0, [1]);
    assert_eq!(named("crates/ac-cli/src/main.rs", line).0, [1]);
    assert_eq!(
        named(hook, "codex-inputs.sqlite3 of Claude\nCodex\n").0,
        [1, 2]
    );
    for test in [
        "a/tests.rs",
        "a/tests/b.rs",
        "a/b_test.rs",
        "a/b_test/c.rs",
        "a/test_b.rs",
    ] {
        assert!(
            test_file(test) && test_file(&format!("crates/{test}")),
            "{test}"
        );
    }
    assert!(test_file("src/testing/io.rs") && test_file("src/model_tests.rs"));
    for core in [
        "src/latest.rs",
        "src/attest/mod.rs",
        "src/contest.rs",
        "src/tests.sql",
    ] {
        assert!(!test_file(core), "{core}");
    }
}
