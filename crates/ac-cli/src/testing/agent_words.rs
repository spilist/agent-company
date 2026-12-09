use std::{collections::HashSet, fs, path::Path};

const PERSISTED: [(&str, &str); 3] = [
    ("/context_hook.rs", "codex-inputs.sqlite3"),
    ("/context_hook.rs", "default 'codex'"),
    ("/fixtures/schema3.json", r#"\"engine\":\"codex\""#),
];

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

#[test]
fn core_names_no_agent_outside_persisted_names() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for core in ["crates/ac-cli", "web/src", "deploy"] {
        walk(&root.join(core), &mut files);
    }
    let (mut named, mut used) = (Vec::new(), HashSet::new());
    for path in files {
        let name = path.strip_prefix(&root).unwrap().to_string_lossy();
        let test = name.ends_with(".rs") && name.contains("test");
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if test || name.ends_with(".md") {
            continue;
        }
        for (index, line) in text.lines().enumerate() {
            let mut line = line.to_lowercase();
            for (entry, (file, persisted)) in PERSISTED.iter().enumerate() {
                if name.ends_with(file) && line.contains(persisted) {
                    line = line.replace(persisted, "");
                    used.insert(entry);
                }
            }
            if ac_agents::ids().any(|id| line.contains(id)) {
                named.push(format!("{name}:{}", index + 1));
            }
        }
    }
    assert!(named.is_empty(), "core names an agent at {named:?}");
    assert_eq!(used.len(), PERSISTED.len(), "remove the stale entry");
}
