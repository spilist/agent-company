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

pub(super) fn full_scope() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS verification scope: Rust format, documentation, structural and web checks. Doctor, Lean/TLA+, isolated Rust, native observers, Playwright, Clippy, hooks and generated freshness NOT run"
    } else {
        "full verification"
    }
}

fn browser_install() -> Result<PathBuf> {
    let root = env::var_os("PLAYWRIGHT_BROWSERS_PATH")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".cache/ms-playwright")))
        .ok_or("missing browser root")?;
    shell_path(
        root,
        &fs::read("web/node_modules/playwright-core/browsers.json")?,
    )
}

fn shell_path(root: PathBuf, bytes: &[u8]) -> Result<PathBuf> {
    if !root.is_absolute() {
        return Err("ambiguous browser root".into());
    }
    let manifest: serde_json::Value = serde_json::from_slice(bytes)?;
    let shell = manifest["browsers"]
        .as_array()
        .ok_or("missing browsers")?
        .iter()
        .find(|item| item["name"] == "chromium-headless-shell")
        .ok_or("missing headless shell")?;
    if !shell["revisionOverrides"].is_null() {
        return Err("platform override".into());
    }
    let revision = shell["revision"]
        .as_str()
        .ok_or("missing revision")?
        .parse::<u64>()?;
    Ok(root.join(format!("chromium_headless_shell-{revision}")))
}

fn browser_key(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    installed(&mut hash, path)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn installed(hash: &mut Sha256, path: &Path) -> Result {
    use std::os::unix::fs::PermissionsExt;
    let meta = path.symlink_metadata()?;
    let name = path.as_os_str().as_encoded_bytes();
    hash.update(name.len().to_le_bytes());
    hash.update(name);
    hash.update(meta.permissions().mode().to_le_bytes());
    if meta.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        hash.update(entries.len().to_le_bytes());
        for entry in entries {
            installed(hash, &entry.path())?;
        }
    } else if meta.is_file() {
        hash.update(meta.len().to_le_bytes());
        if std::io::copy(&mut fs::File::open(path)?, hash)? != meta.len() {
            return Err("browser changed while reading".into());
        }
    } else {
        return Err("unsupported browser file".into());
    }
    Ok(())
}

pub(super) fn fingerprint_for(slot: bool, scope: &str) -> Option<String> {
    let mut hash = Sha256::new();
    let mut add = |name: &str, value: String| {
        hash.update(name.as_bytes());
        hash.update([0]);
        hash.update(value.trim().as_bytes());
        hash.update([0]);
    };
    add("scope", scope.to_owned());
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
    if !cfg!(target_os = "macos") {
        add(
            "playwright",
            output(command("web/node_modules/.bin/playwright").arg("--version")).ok()?,
        );
        add(
            "chromium-headless-shell",
            browser_key(&browser_install().ok()?).ok()?,
        );
    }
    Some(format!("{:x}", hash.finalize()))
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

fn read_marker(dir: &Path, tree: &str) -> Option<(String, String, String, String)> {
    let text = fs::read_to_string(dir.join(&tree[..2])).ok()?;
    let mut lines = text.lines();
    Some((
        lines.next()?.to_owned(),
        lines.next()?.to_owned(),
        lines.next()?.to_owned(),
        lines.next().unwrap_or_default().to_owned(),
    ))
}

pub(super) fn skip_if_reused(tree: &Option<String>, slot: bool, scope: &str) -> Result<bool> {
    let Some(tree) = tree else {
        return Ok(false);
    };
    let not_forced = env::var_os("AC_VERIFY_NO_REUSE").is_none_or(|v| v.is_empty());
    if !not_forced {
        return Ok(false);
    }
    let Some((saved_tree, saved_fingerprint, millis, saved_scope)) =
        read_marker(&directory()?, tree)
    else {
        return Ok(false);
    };
    let Some(fingerprint) = fingerprint_for(slot, scope) else {
        return Ok(false);
    };
    if reuse_ok(
        &saved_tree,
        tree,
        &saved_fingerprint,
        &fingerprint,
        super::clean_tree().as_ref() == Some(tree),
        not_forced,
    ) && saved_scope == scope
    {
        eprintln!(
            "== Local verification reuse ==\nReused passing {} for tree {tree} (recorded {millis} ms) with matching environment; set AC_VERIFY_NO_REUSE=1 to run again.",
            scope
        );
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn record(
    tree: &str,
    slot: bool,
    millis: u128,
    before: Option<String>,
    scope: &str,
) -> Result<()> {
    let Some(key) = before else { return Ok(()) };
    if fingerprint_for(slot, scope).as_ref() != Some(&key) {
        return Ok(());
    }
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    let file = tempfile::NamedTempFile::new_in(&dir)?;
    fs::write(file.path(), format!("{tree}\n{key}\n{millis}\n{scope}\n"))?;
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
    eprintln!("Passed {}", full_scope());
    Ok(())
}

pub(super) fn cases() -> Result {
    let tree = "a".repeat(40);
    let other = "b".repeat(40);
    let dir = tempfile::tempdir()?;
    let marker = dir.path().join(&tree[..2]);
    fs::write(&marker, format!("{tree}\nfp1\n123\nfull verification\n"))?;
    let (saved, saved_fp, millis, saved_scope) =
        read_marker(dir.path(), &tree).ok_or("missing marker")?;
    assert_eq!(
        (
            saved.as_str(),
            saved_fp.as_str(),
            millis.as_str(),
            saved_scope.as_str()
        ),
        (tree.as_str(), "fp1", "123", "full verification")
    );
    assert_ne!(saved_scope, "documentation-only scope");
    assert!(reuse_ok(&saved, &tree, &saved_fp, "fp1", true, true));
    assert!(
        !reuse_ok(&saved, &other, &saved_fp, "fp1", true, true),
        "tree mismatch"
    );
    assert!(
        !reuse_ok(&saved, &tree, &saved_fp, "fp2", true, true),
        "environment mismatch"
    );
    let manifest = br#"{"browsers":[{"name":"chromium","revision":"4"},{"name":"chromium-headless-shell","revision":"5"}]}"#;
    let shell = shell_path(dir.path().to_owned(), manifest)?;
    assert_eq!(shell, dir.path().join("chromium_headless_shell-5"));
    fs::create_dir(&shell)?;
    let executable = shell.join("chrome-headless-shell");
    let observe = || browser_key(&shell);
    fs::write(&executable, "old")?;
    let original = observe()?;
    fs::write(&executable, "new")?;
    assert!(!reuse_ok(&saved, &tree, &original, &observe()?, true, true));
    fs::remove_file(executable)?;
    assert!(!reuse_ok(&saved, &tree, &original, &observe()?, true, true));
    fs::remove_dir(&shell)?;
    assert!(observe().is_err());
    Ok(())
}
