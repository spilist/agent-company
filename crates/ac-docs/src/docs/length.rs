use super::{Report, Violation, generated};
use std::{collections::BTreeMap, fs, io, path::Path, process::Command};

pub fn check(
    root: &Path,
    base_flag: Option<&str>,
    list: bool,
    node: fn() -> Command,
) -> io::Result<Vec<Report>> {
    if let Some(rev) = base_flag {
        let spec = format!("{rev}^{{commit}}");
        if git_output(root, &["rev-parse", "--verify", &spec]).is_none() {
            return Err(io::Error::other(format!("unknown base revision: {rev}")));
        }
    }
    let base = resolve_base(root, base_flag);
    let rename_map = base
        .as_deref()
        .map(|rev| rename_map(root, rev))
        .unwrap_or_default();
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    let mut totals = [0usize; 7];
    let recorded = base_flag
        .map(str::to_owned)
        .or_else(|| super::sources::base().ok());
    let mut reports = super::comments::check(root, recorded.as_deref(), &files, list, node)?;
    let mut rows = Vec::new();
    for path in files {
        let name = path.to_string_lossy();
        let ext = path.extension().and_then(|v| v.to_str()).unwrap_or("");
        let generated = generated(&name);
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
        // Vendored code is imported by subtree and does not belong to the
        // 500-line ratchet; count it above but do not enforce it.
        let vendored = name.starts_with("vendor/");
        if vendored || generated || !(matches!(ext, "rs" | "lean") || category == 6) || lines <= 500
        {
            continue;
        }
        let before = base
            .as_deref()
            .map(|rev| base_lines(root, rev, name.as_ref(), &rename_map));
        if before.is_some() {
            rows.push((path.clone(), before.unwrap_or(0), lines));
        }
        let record = before.map(|count| count as u64);
        if !generated::length_accepts(lines as u64, record) {
            let message = match before {
                Some(before) => format!(
                    "grows from {before} to {lines} lines; limit is 500 or the merge-base record; shorten the file or split it along its owner."
                ),
                None => format!("{lines} lines; limit is 500; length history is unavailable."),
            };
            reports.push(Report {
                path,
                errors: vec![Violation::new("file.length", &message)],
            });
        }
    }
    for (path, before, after) in &rows {
        println!("{}: {before} -> {after} lines", path.display());
    }
    if base.is_none() {
        println!("size facts unavailable: no git base; enforcing 500");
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

pub(super) fn generated(name: &str) -> bool {
    name.rsplit('/').next() == Some("generated.rs")
        || super::outputs_generated::OUTPUTS.contains(&name)
        || (name.ends_with(".tla") && name.contains("/spec/generated/"))
}

pub(super) fn git_output(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    if out.status.success() {
        Some(out.stdout)
    } else {
        None
    }
}

fn resolve_base(root: &Path, base_flag: Option<&str>) -> Option<String> {
    if let Some(rev) = base_flag {
        return Some(rev.to_owned());
    }
    if let Some(stdout) = git_output(root, &["merge-base", "HEAD", "origin/main"]) {
        let rev = String::from_utf8_lossy(&stdout).trim().to_owned();
        if !rev.is_empty() {
            return Some(rev);
        }
    }
    if let Some(stdout) = git_output(root, &["rev-parse", "HEAD"]) {
        let rev = String::from_utf8_lossy(&stdout).trim().to_owned();
        if !rev.is_empty() {
            println!("length base: HEAD fallback (origin/main unavailable)");
            return Some(rev);
        }
    }
    None
}

fn rename_map(root: &Path, base: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Some(stdout) = git_output(root, &["diff", "--name-status", "-M", base]) {
        let text = String::from_utf8_lossy(&stdout);
        for line in text.lines() {
            let mut parts = line.split('\t');
            let status = parts.next().unwrap_or("");
            if status.starts_with('R')
                && let (Some(old), Some(new)) = (parts.next(), parts.next())
            {
                map.insert(new.to_owned(), old.to_owned());
            }
        }
    }
    map
}

fn repo_path(root: &Path, name: &str) -> String {
    if let Some(stdout) = git_output(root, &["rev-parse", "--show-toplevel"]) {
        let toplevel = String::from_utf8_lossy(&stdout).trim().to_owned();
        let absolute = root
            .canonicalize()
            .unwrap_or_else(|_| root.to_path_buf())
            .join(name);
        if let Ok(relative) = absolute.strip_prefix(&toplevel) {
            return relative.to_string_lossy().into_owned();
        }
    }
    name.to_owned()
}

fn base_lines(root: &Path, base: &str, name: &str, rename_map: &BTreeMap<String, String>) -> usize {
    let repo_name = repo_path(root, name);
    let mut key = repo_name.clone();
    if let Some(old) = rename_map.get(&repo_name) {
        key = old.clone();
    }
    let spec = format!("{base}:{key}");
    if let Some(bytes) = git_output(root, &["show", &spec]) {
        bytes.iter().filter(|&&b| b == b'\n').count()
            + usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"))
    } else {
        0
    }
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<std::path::PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if matches!(name.as_ref(), ".lake" | "target")
            || (dir == root && matches!(name.as_ref(), ".git" | ".tools"))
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
