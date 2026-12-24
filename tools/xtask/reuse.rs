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

fn scope_for(os: &str) -> &'static str {
    if os == "linux" {
        "full verification"
    } else {
        include_str!("../verification_scope.txt").trim()
    }
}

pub(super) fn full_scope() -> &'static str {
    scope_for(env::consts::OS)
}

fn browser_root_for(
    home: Option<PathBuf>,
    configured: Option<PathBuf>,
    macos: bool,
) -> Result<PathBuf> {
    let default = home.map(|home| {
        if macos {
            home.join("Library/Caches/ms-playwright")
        } else {
            home.join(".cache/ms-playwright")
        }
    });
    configured.or(default).ok_or("missing browser root".into())
}

fn browser_install() -> Result<PathBuf> {
    let root = browser_root_for(
        env::home_dir(),
        env::var_os("PLAYWRIGHT_BROWSERS_PATH").map(PathBuf::from),
        cfg!(target_os = "macos"),
    )?;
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

fn playwright_version(path: &Path) -> Option<String> {
    let version = output(command(path.to_str()?).arg("--version")).ok()?;
    (!version.trim().is_empty()).then_some(version)
}

fn browser_inputs(browser: Result<PathBuf>, cli: &Path) -> Option<(String, String)> {
    let version = playwright_version(cli)?;
    let key = browser_key(&browser.ok()?).ok()?;
    Some((version, key))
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
    add("playwright-scope", super::ci::local_playwright_scope());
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
        ("pnpm", "pnpm", &["--version"][..]),
        ("lake", "lake", &["--version"][..]),
        ("bwrap", "bwrap", &["--version"][..]),
        ("strace", ".tools/bin/strace", &["-V"][..]),
        ("java", "java", &["-version"][..]),
    ] {
        add(name, tool_version(program, args));
    }
    let (playwright, browser) = browser_inputs(
        browser_install(),
        Path::new("web/node_modules/.bin/playwright"),
    )?;
    add("playwright", playwright);
    add("chromium-headless-shell", browser);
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
    if !not_forced || super::passed::hosted() {
        return Ok(false);
    }
    let seen = Now {
        fingerprint: || fingerprint_for(slot, scope),
        clean: || super::clean_tree().as_ref() == Some(tree),
        models: super::formal::kept,
    };
    Ok(seen.stands(&directory()?, tree, scope))
}

struct Now<F, C, M> {
    fingerprint: F,
    clean: C,
    models: M,
}

impl<F, C, M> Now<F, C, M>
where
    F: Fn() -> Option<String>,
    C: Fn() -> bool,
    M: Fn() -> Result<bool>,
{
    fn stands(&self, dir: &Path, tree: &str, scope: &str) -> bool {
        let Some((saved_tree, saved_fingerprint, millis, saved_scope)) = read_marker(dir, tree)
        else {
            return false;
        };
        let Some(fingerprint) = (self.fingerprint)() else {
            return false;
        };
        let clean = (self.clean)();
        if saved_scope != scope
            || !reuse_ok(
                &saved_tree,
                tree,
                &saved_fingerprint,
                &fingerprint,
                clean,
                true,
            )
            || (scope != super::docscope::DOCS_SCOPE && !self.models_stand())
        {
            return false;
        }
        eprintln!(
            "== Local verification reuse ==\nReused passing {scope} for tree {tree} (recorded {millis}) with matching environment; set AC_VERIFY_NO_REUSE=1 to run again."
        );
        true
    }

    fn models_stand(&self) -> bool {
        (self.models)().unwrap_or_else(|error| {
            eprintln!("The kept model results cannot be read, so verification runs again: {error}");
            false
        })
    }
}

fn took(millis: u128, ran: usize, reused: usize) -> String {
    format!("{millis} ms; models: {ran} ran, {reused} reused")
}

pub(super) fn begin(tree: &Option<String>, slot: bool, scope: &str) -> Result<Option<String>> {
    let Some(tree) = tree else { return Ok(None) };
    forget(&directory()?, tree, |saved| saved == scope)?;
    Ok(fingerprint_for(slot, scope))
}

pub(super) fn judged(tree: &Option<String>, work: impl FnOnce() -> Result) -> Result {
    judged_in(&directory()?, tree, work)
}

fn judged_in(dir: &Path, tree: &Option<String>, work: impl FnOnce() -> Result) -> Result {
    let done = work();
    if done.is_err()
        && let Some(tree) = tree
        && let Err(error) = forget(dir, tree, |_| true)
    {
        eprintln!("The reuse marker of failed tree {tree} is still there: {error}");
    }
    done
}

fn forget(dir: &Path, tree: &str, scope: impl Fn(&str) -> bool) -> Result {
    let Some((saved_tree, _, _, saved_scope)) = read_marker(dir, tree) else {
        return Ok(());
    };
    if saved_tree != tree || !scope(&saved_scope) {
        return Ok(());
    }
    match fs::remove_file(dir.join(&tree[..2])) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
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
    let counts = super::passed::counts();
    let took = took(millis, counts.ran, counts.reused);
    write_marker(&directory()?, tree, &key, &took, scope)
}

fn write_marker(dir: &Path, tree: &str, key: &str, took: &str, scope: &str) -> Result {
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(file.path(), format!("{tree}\n{key}\n{took}\n{scope}\n"))?;
    file.persist(dir.join(&tree[..2]))?;
    Ok(())
}

fn model_cases() -> Result {
    use super::{docscope::DOCS_SCOPE, passed::Book};
    let temp = tempfile::tempdir()?;
    let (markers, records) = (temp.path().join("markers"), temp.path().join("records"));
    let tree = "a".repeat(40);
    let book = |hosted| Book::at(&records, false, hosted);
    let model = |hosted, passes: bool| {
        let work = || {
            passes
                .then_some(())
                .ok_or_else(|| "found a violation".into())
        };
        book(hosted).check("a/b", false, || Ok("inputs".into()), work)
    };
    let skips = |scope| {
        let seen = Now {
            fingerprint: || Some("key".into()),
            clean: || true,
            models: || book(false).stands("a/b", "inputs"),
        };
        seen.stands(&markers, &tree, scope)
    };
    let mark = |scope| write_marker(&markers, &tree, "key", &took(9, 1, 0), scope);
    let full = full_scope();

    mark(full)?;
    assert!(!skips(full), "no model record");
    model(false, true)?;
    assert!(skips(full), "a full pass and its own records");
    assert!(!skips(DOCS_SCOPE), "another scope");
    forget(&markers, &tree, |saved| saved == DOCS_SCOPE)?;
    forget(&markers, &format!("{}b", &tree[1..]), |_| true)?;
    assert!(skips(full), "another scope or tree began");
    forget(&markers, &tree, |saved| saved == full)?;
    assert!(!skips(full), "a run began and has not passed");
    forget(&markers, &tree, |saved| saved == full)?;
    mark(full)?;
    assert!(skips(full), "it passed");
    let judge = |passes: bool| {
        judged_in(&markers, &Some(tree.clone()), || {
            passes.then_some(()).ok_or_else(|| "a check failed".into())
        })
    };
    judge(true)?;
    assert!(skips(full), "another run passed");
    assert!(judge(false).is_err());
    assert!(!skips(full), "another run of the tree failed after it");
    mark(full)?;
    assert!(model(false, false).is_err());
    assert!(!skips(full), "a model failed after the full pass");
    model(false, true)?;
    assert!(!skips(full), "a model passed only after failing");
    mark(DOCS_SCOPE)?;
    assert!(skips(DOCS_SCOPE), "documentation reads no model");
    mark(full)?;
    fs::write(records.join("a-b.json"), "cut off")?;
    assert!(!skips(full), "a damaged model record");
    model(false, true)?;
    assert!(skips(full), "the next run repaired it");
    assert!(model(true, false).is_err());
    assert!(!skips(full), "a model failed with CI set by hand");
    Ok(())
}

pub(super) fn cases() -> Result {
    model_cases()?;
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
    fs::remove_file(&executable)?;
    assert!(!reuse_ok(&saved, &tree, &original, &observe()?, true, true));
    fs::remove_dir(&shell)?;
    assert!(observe().is_err());
    assert_eq!(scope_for("linux"), "full verification");
    let mac = scope_for("macos");
    assert!(mac.contains("deferred to Linux CI"), "{mac}");
    assert!(mac.contains("isolation proof"), "{mac}");
    assert!(mac.contains("not claimed passed"), "{mac}");
    assert!(!mac.contains("full verification"), "{mac}");
    let home = PathBuf::from("/tmp/example");
    assert_eq!(
        browser_root_for(Some(home.clone()), None, false)?,
        home.join(".cache/ms-playwright")
    );
    assert_eq!(
        browser_root_for(Some(home), None, true)?,
        PathBuf::from("/tmp/example/Library/Caches/ms-playwright")
    );
    assert_eq!(
        browser_root_for(None, Some(PathBuf::from("/cache")), true)?,
        PathBuf::from("/cache")
    );
    assert!(browser_root_for(None, None, true).is_err());
    use std::os::unix::fs::{PermissionsExt, symlink};
    let script = dir.path().join("echo");
    symlink("/bin/echo", &script)?;
    assert!(playwright_version(&script).is_some_and(|version| !version.is_empty()));
    assert!(playwright_version(&dir.path().join("missing")).is_none());
    let broken = dir.path().join("false");
    symlink("/usr/bin/false", &broken)?;
    assert!(playwright_version(&broken).is_none());
    let browser = dir.path().join("browser");
    fs::create_dir(&browser)?;
    let file = browser.join("chrome-headless-shell");
    fs::write(&file, "fixture")?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
    assert!(browser_inputs(Ok(browser.clone()), &script).is_some());
    assert!(browser_inputs(Ok(browser.clone()), &dir.path().join("missing")).is_none());
    assert!(browser_inputs(Ok(browser.clone()), &broken).is_none());
    assert!(browser_inputs(Err("missing browser root".into()), &script).is_none());
    let empty = dir.path().join("empty");
    fs::write(&empty, concat!("#", "!/bin/sh\nexit 0\n"))?;
    fs::set_permissions(&empty, fs::Permissions::from_mode(0o755))?;
    assert!(browser_inputs(Ok(browser), &empty).is_none());
    Ok(())
}
