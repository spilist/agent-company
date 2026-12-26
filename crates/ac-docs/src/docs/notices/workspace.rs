use super::{Audit, Issue, audit_source, validate_catalog};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

fn collect_svelte(root: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?
        .filter_map(std::result::Result::ok)
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_svelte(root, &path, files)?;
        } else if path.extension().is_some_and(|ext| ext == "svelte") {
            files.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
        }
    }
    Ok(())
}

pub fn audit_workspace(root: &Path) -> io::Result<Audit> {
    let catalog_path = root.join("notices.json");
    let catalog = match fs::read_to_string(&catalog_path) {
        Ok(text) => serde_json::from_str::<Value>(&text)
            .map_err(|cause| format!("cannot read catalog: {cause}")),
        Err(cause) => Err(format!("cannot read catalog: {cause}")),
    };
    let raw = match catalog {
        Ok(raw) => raw,
        Err(message) => {
            return Ok(Audit {
                entries: BTreeMap::new(),
                referenced: Vec::new(),
                issues: vec![Issue {
                    file: "src/notices.json".into(),
                    line: 1,
                    message,
                }],
            });
        }
    };
    let (entries, messages) = validate_catalog(&raw);
    let mut issues: Vec<Issue> = messages
        .into_iter()
        .map(|message| Issue {
            file: "src/notices.json".into(),
            line: 1,
            message,
        })
        .collect();
    let mut referenced = BTreeSet::new();
    let mut files = Vec::new();
    collect_svelte(root, root, &mut files)?;
    for relative in files {
        let relative = relative.to_string_lossy().replace('\\', "/");
        if relative == "Notice.svelte" || relative == "routes/design/+page.svelte" {
            continue;
        }
        let source = fs::read_to_string(root.join(&relative))?;
        let file = format!("src/{relative}");
        issues.extend(audit_source(&source, &file, &entries, &mut referenced));
    }
    for id in entries.keys() {
        if !referenced.contains(id) {
            issues.push(Issue {
                file: "src/notices.json".into(),
                line: 1,
                message: format!("{id}: catalog entry is not used by any <Notice>"),
            });
        }
    }
    Ok(Audit {
        entries,
        referenced: referenced.into_iter().collect(),
        issues,
    })
}
