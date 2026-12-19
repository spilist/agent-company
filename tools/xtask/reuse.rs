use super::{Result, command, git, output};
use crate::generated;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn directory() -> Result<PathBuf> {
    let common = PathBuf::from(git(&["rev-parse", "--git-common-dir"])?);
    Ok(common.join("ac-verify").join("reuse"))
}

fn tool_version(program: &str, args: &[&str]) -> String {
    let mut cmd = command(program);
    cmd.args(args);
    cmd.output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| {
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        })
        .unwrap_or_else(|| "missing".into())
}

fn scope() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS verification scope: Rust format, doctor, documentation, structural and web checks; Linux-only Lean/TLA+/isolated Rust/Playwright and Clippy/hook/generated-freshness checks NOT run"
    } else {
        "full verification"
    }
}

fn fingerprint(slot: bool) -> String {
    let mut hash = Sha256::new();
    let mut add = |name: &str, value: String| {
        hash.update(name.as_bytes());
        hash.update([0]);
        hash.update(value.trim().as_bytes());
        hash.update([0]);
    };
    add("scope", scope().to_owned());
    add(
        "worktree",
        super::git(&["rev-parse", "--show-toplevel"]).unwrap_or_default(),
    );
    add("os", env::consts::OS.to_owned());
    add("arch", env::consts::ARCH.to_owned());
    add("slot", slot.to_string());
    let mut variables: Vec<_> = env::vars_os()
        .filter(|(key, _)| {
            !matches!(
                key.to_str(),
                Some("_" | "PWD" | "OLDPWD" | "SHLVL" | "AC_VERIFY_NO_REUSE")
            )
        })
        .collect();
    variables.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, value) in variables {
        add(
            &format!("env:{}", key.to_string_lossy()),
            value.to_string_lossy().into_owned(),
        );
    }
    for (name, program, args) in [
        ("rustc", "rustc", &["--version"][..]),
        ("cargo", "cargo", &["--version"][..]),
        ("node", "node", &["--version"][..]),
        ("npm", "npm", &["--version"][..]),
        ("lake", "lake", &["--version"][..]),
        ("bwrap", "bwrap", &["--version"][..]),
        ("strace", "strace", &["-V"][..]),
        ("java", "java", &["-version"][..]),
    ] {
        add(name, tool_version(program, args));
    }
    let playwright = Path::new("web/node_modules/.bin/playwright");
    add(
        "playwright",
        if playwright.exists() {
            tool_version("web/node_modules/.bin/playwright", &["--version"])
        } else {
            "missing".into()
        },
    );
    format!("{:x}", hash.finalize())
}

fn reuse_ok(
    saved_tree: &str,
    tree: &str,
    saved_fingerprint: &str,
    fingerprint: &str,
    clean: bool,
    not_forced: bool,
) -> bool {
    generated::verify_reuse(
        saved_tree == tree,
        saved_fingerprint == fingerprint,
        clean,
        not_forced,
    )
}

fn read_marker(dir: &Path, tree: &str) -> Option<(String, String, String)> {
    let text = fs::read_to_string(dir.join(&tree[..2])).ok()?;
    let mut lines = text.lines();
    Some((
        lines.next()?.to_owned(),
        lines.next()?.to_owned(),
        lines.next()?.to_owned(),
    ))
}

pub(super) fn skip_if_reused(tree: &Option<String>, slot: bool) -> Result<bool> {
    let Some(tree) = tree else {
        return Ok(false);
    };
    let not_forced = env::var_os("AC_VERIFY_NO_REUSE").is_none_or(|v| v.is_empty());
    if !not_forced {
        return Ok(false);
    }
    let fingerprint = fingerprint(slot);
    let Some((saved_tree, saved_fingerprint, millis)) = read_marker(&directory()?, tree) else {
        return Ok(false);
    };
    if reuse_ok(
        &saved_tree,
        tree,
        &saved_fingerprint,
        &fingerprint,
        true,
        not_forced,
    ) {
        eprintln!(
            "== Local verification reuse ==\nReused passing {} for tree {tree} (recorded {millis} ms) with matching environment; set AC_VERIFY_NO_REUSE=1 to run again.",
            scope()
        );
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn record(tree: &str, slot: bool, millis: u128) -> Result<()> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    let file = tempfile::NamedTempFile::new_in(&dir)?;
    fs::write(
        file.path(),
        format!("{tree}\n{}\n{millis}\n", fingerprint(slot)),
    )?;
    file.persist(dir.join(&tree[..2]))?;
    Ok(())
}

#[allow(dead_code)]
pub(super) fn verify_macos() -> Result {
    if super::slot()? {
        super::prepare::own_tools()?;
        super::prepare::tools_share()?;
    }
    super::phase("Rust format", super::format_rust)?;
    super::verify_docs()?;
    super::phase("Web checks", super::web::checks)?;
    eprintln!(
        "macOS verification scope passed: Rust format, doctor, documentation, structural and web checks. Linux-only Lean/TLA+ models, isolated Rust/process tests, native observers and Playwright browser runs and Clippy, hook tests and generated-freshness checks were NOT run; full gate remains on Linux/CI."
    );
    Ok(())
}

pub(super) fn cases() -> Result {
    let tree = "a".repeat(40);
    let other = "b".repeat(40);
    let dir = tempfile::tempdir()?;
    let marker = dir.path().join(&tree[..2]);
    fs::write(&marker, format!("{tree}\nfp1\n123\n"))?;
    let (saved, saved_fp, millis) = read_marker(dir.path(), &tree).ok_or("missing marker")?;
    assert_eq!(
        (saved.as_str(), saved_fp.as_str(), millis.as_str()),
        (tree.as_str(), "fp1", "123")
    );
    assert!(reuse_ok(&saved, &tree, &saved_fp, "fp1", true, true));
    assert!(
        !reuse_ok(&saved, &other, &saved_fp, "fp1", true, true),
        "tree mismatch"
    );
    assert!(
        !reuse_ok(&saved, &tree, &saved_fp, "fp2", true, true),
        "environment mismatch"
    );
    assert!(
        !reuse_ok(&saved, &tree, &saved_fp, "fp1", false, true),
        "dirty tree"
    );
    assert!(
        !reuse_ok(&saved, &tree, &saved_fp, "fp1", true, false),
        "forced rerun"
    );
    let _ = output(command("git").arg("--version"))?;
    Ok(())
}
