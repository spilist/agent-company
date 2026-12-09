use super::{Report, Violation, generated};
use std::{collections::BTreeMap, fs, io, path::Path};

pub fn check(root: &Path) -> io::Result<Vec<Report>> {
    let baseline = root.join("docs/design/length-baseline.txt");
    let mut records = BTreeMap::new();
    for line in fs::read_to_string(&baseline)?.lines() {
        let (count, path) = line
            .split_once(' ')
            .ok_or_else(|| io::Error::other("invalid length baseline"))?;
        let count: usize = count.parse().map_err(io::Error::other)?;
        if records.insert(path.to_owned(), count).is_some() {
            return Err(io::Error::other("duplicate length baseline entry"));
        }
    }
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    let mut totals = [0usize; 7];
    let mut reports = Vec::new();
    for path in files {
        let name = path.to_string_lossy();
        let ext = path.extension().and_then(|v| v.to_str()).unwrap_or("");
        let generated = path.file_name().is_some_and(|v| v == "generated.rs")
            || (ext == "tla" && name.contains("/spec/generated/"));
        let category = if generated {
            Some(4)
        } else if ext == "rs" {
            Some(if name.contains("test") { 1 } else { 0 })
        } else if ext == "lean" {
            Some(2)
        } else if ext == "tla" {
            Some(3)
        } else if ext == "md" {
            Some(5)
        } else if name.starts_with("web/src/") && matches!(ext, "ts" | "svelte") {
            Some(6)
        } else {
            None
        };
        let Some(category) = category else { continue };
        let bytes = fs::read(root.join(&path))?;
        let lines = bytes.iter().filter(|&&b| b == b'\n').count()
            + usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"));
        totals[category] += lines;
        if !generated && (matches!(ext, "rs" | "lean") || category == 6) {
            let record = records.remove(name.as_ref());
            if !generated::length_accepts(lines as u64, record.map(|count| count as u64)) {
                reports.push(Report { path, errors: vec![Violation::new("file.length", &format!("{lines} lines; limit is 500 or the exact baseline record {record:?}; lower or remove stale entries."))] });
            }
        }
    }
    for (path, _) in records {
        reports.push(Report {
            path: path.into(),
            errors: vec![Violation::new(
                "file.length",
                "Remove stale baseline entry.",
            )],
        });
    }
    for (name, count) in [
        "rust",
        "rust-test",
        "lean",
        "tla",
        "generated",
        "docs",
        "web",
    ]
    .iter()
    .zip(totals)
    {
        println!("{name}: {count} lines");
    }
    Ok(reports)
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<std::path::PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == ".lake"
            || (dir == root && matches!(name.as_ref(), ".git" | ".tools" | "target"))
            || (dir == root.join("web")
                && matches!(name.as_ref(), "node_modules" | "build" | "dist"))
        {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(root, &entry.path(), files)?;
        } else if kind.is_file() {
            files.push(entry.path().strip_prefix(root).unwrap().to_owned());
        }
    }
    Ok(())
}
