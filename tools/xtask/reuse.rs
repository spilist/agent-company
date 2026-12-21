use super::{Result, command, git, output, verify_environment as environment};
use crate::generated;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub(super) fn fixture(argv: &[String]) -> bool {
    if Path::new(&argv[0])
        .file_name()
        .is_some_and(|n| n == "ac-test-playwright")
        && argv.get(1).is_some_and(|arg| arg == "--version")
    {
        println!("Version 1.2.3");
        return true;
    }
    false
}

fn directory() -> Result<PathBuf> {
    let common = PathBuf::from(git(&["rev-parse", "--git-common-dir"])?);
    Ok(common.join("ac-verify").join("reuse"))
}

fn receipt_directory() -> Result<PathBuf> {
    let common = PathBuf::from(git(&["rev-parse", "--git-common-dir"])?);
    Ok(common.join("ac-verify").join("receipts"))
}

fn write_marker(dir: &Path, name: &str, text: &str) -> Result<()> {
    fs::create_dir_all(dir)?;
    let file = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(file.path(), text)?;
    file.persist(dir.join(name))?;
    Ok(())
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

pub(super) fn scope_token(scope: &str) -> Result<environment::Scope> {
    environment::Scope::from_long(scope)
        .ok_or_else(|| format!("Unknown verification scope {scope:?}").into())
}

fn fingerprint_for(slot: bool, scope: &str, observed: &environment::Observed) -> Option<String> {
    let kind = environment::Scope::from_long(scope)?;
    if kind != environment::Scope::Docs
        && (observed.playwright_raw.trim().is_empty()
            || observed.playwright_raw.trim() == "missing")
    {
        return None;
    }
    if kind != environment::Scope::Docs && observed.browser.is_none() {
        return None;
    }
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
    add("os", observed.os.clone());
    add("arch", observed.arch.clone());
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
    for (name, value) in &observed.raw {
        add(name, value.clone());
    }
    add("playwright", observed.playwright_raw.clone());
    add("tlc", observed.tlc.clone());
    add("nose", observed.nose.clone());
    add("environment-digest", observed.env_digest.clone());
    if let Some(key) = &observed.browser {
        add("chromium-headless-shell", key.clone());
    }
    Some(format!("{:x}", hash.finalize()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Before {
    pub(super) fingerprint: String,
    pub(super) environment: String,
}

pub(super) fn before(slot: bool, scope: &str) -> Option<Before> {
    let observed = environment::observe(Path::new("."));
    Some(Before {
        fingerprint: fingerprint_for(slot, scope, &observed)?,
        environment: observed.descriptor(),
    })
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

#[derive(Debug, PartialEq, Eq)]
struct Marker {
    tree: String,
    fingerprint: String,
    millis: String,
    scope: String,
    environment: String,
}

fn read_marker(dir: &Path, tree: &str) -> Option<Marker> {
    let text = fs::read_to_string(dir.join(&tree[..2])).ok()?;
    let mut lines = text.lines();
    let marker = Marker {
        tree: lines.next()?.to_owned(),
        fingerprint: lines.next()?.to_owned(),
        millis: lines.next()?.to_owned(),
        scope: lines.next()?.to_owned(),
        environment: lines.next()?.to_owned(),
    };
    lines.next().is_none().then_some(marker)
}

fn receipt_key(tree: &str, text: &str) -> Result<String> {
    let digest = text.lines().nth(1).ok_or("missing receipt digest")?;
    Ok(format!("{tree}-{digest}"))
}

fn receipt_text(tree: &str, environment: &str, scope: &str, millis: u128) -> Result<String> {
    let token = scope_token(scope)?;
    let fields = environment::EnvironmentFields::parse(environment)?;
    Ok(format!(
        "{tree}\n{}\n{millis}\n",
        fields.scope_digest(token)
    ))
}

fn matching_receipt(dir: &Path, tree: &str, marker: &Marker) -> bool {
    let Ok(millis) = marker.millis.parse::<i64>() else {
        return false;
    };
    if millis <= 0 || tree != marker.tree {
        return false;
    }
    let Ok(text) = receipt_text(tree, &marker.environment, &marker.scope, millis as u128) else {
        return false;
    };
    receipt_key(tree, &text)
        .is_ok_and(|key| fs::read_to_string(dir.join(key)).is_ok_and(|saved| saved == text))
}

pub(super) fn skip_if_reused(tree: &Option<String>, slot: bool, scope: &str) -> Result<bool> {
    let Some(tree) = tree else {
        return Ok(false);
    };
    let not_forced = env::var_os("AC_VERIFY_NO_REUSE").is_none_or(|v| v.is_empty());
    if !not_forced {
        return Ok(false);
    }
    let Some(marker) = read_marker(&directory()?, tree) else {
        return Ok(false);
    };
    if !matching_receipt(&receipt_directory()?, tree, &marker) {
        return Ok(false);
    }
    let Some(current) = before(slot, scope) else {
        return Ok(false);
    };
    if reuse_ok(
        &marker.tree,
        tree,
        &marker.fingerprint,
        &current.fingerprint,
        super::clean_tree().as_ref() == Some(tree),
        not_forced,
    ) && marker.scope == scope
        && marker.environment == current.environment
    {
        eprintln!(
            "== Local verification reuse ==\nReused passing {} for tree {tree} (recorded {} ms) with matching environment; set AC_VERIFY_NO_REUSE=1 to run again.",
            scope, marker.millis
        );
        let text = receipt_text(
            tree,
            &marker.environment,
            scope,
            marker.millis.parse().unwrap_or(0),
        )?;
        if let Err(error) = carry_in(Path::new("."), tree, &text) {
            eprintln!("Verification receipt not stored for hand-off: {error}");
        }
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn record(
    tree: &str,
    slot: bool,
    millis: u128,
    before: Option<Before>,
    scope: &str,
) -> Result<()> {
    let Some(before) = before else { return Ok(()) };
    let Some(current) = self::before(slot, scope) else {
        return Ok(());
    };
    if current != before {
        return Ok(());
    }
    record_in(
        &directory()?,
        &receipt_directory()?,
        tree,
        &before.fingerprint,
        millis,
        scope,
        &before.environment,
    )?;
    if let Err(error) = carry_in(
        Path::new("."),
        tree,
        &receipt_text(tree, &before.environment, scope, millis)?,
    ) {
        eprintln!("Verification receipt not stored for hand-off: {error}");
    }
    Ok(())
}

fn carry_in(repo: &Path, tree: &str, text: &str) -> Result {
    use std::{io::Write, process::Stdio};
    let mut hash = command("git")
        .current_dir(repo)
        .args(["hash-object", "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    hash.stdin
        .take()
        .ok_or("no stdin")?
        .write_all(text.as_bytes())?;
    let out = hash.wait_with_output()?;
    if !out.status.success() {
        return Err("git hash-object failed".into());
    }
    let blob = String::from_utf8(out.stdout)?;
    let name = format!("refs/ac-verify/{}", receipt_key(tree, text)?);
    output(
        command("git")
            .current_dir(repo)
            .args(["update-ref", &name, blob.trim()]),
    )?;
    eprintln!("Verification receipt ref: {name}");
    Ok(())
}

fn record_in(
    dir: &Path,
    receipts: &Path,
    tree: &str,
    key: &str,
    millis: u128,
    scope: &str,
    environment: &str,
) -> Result<()> {
    let text = receipt_text(tree, environment, scope, millis)?;
    write_marker(receipts, &receipt_key(tree, &text)?, &text)?;
    write_marker(
        dir,
        &tree[..2],
        &format!("{tree}\n{key}\n{millis}\n{scope}\n{environment}\n"),
    )?;
    Ok(())
}

pub(super) fn cases() -> Result {
    let mut observed = environment::observe(Path::new("."));
    observed.playwright_raw = "Version 1.65.2".into();
    observed.browser = Some("browser".into());
    let macos = scope_for("macos");
    let docs = "documentation-only scope: fixture";
    assert_eq!(scope_for("linux"), "full verification");
    assert!(macos.contains("deferred to Linux CI"), "{macos}");
    assert!(macos.contains("not claimed passed"), "{macos}");
    assert!(!macos.contains("full verification"), "{macos}");
    assert_eq!(
        environment::Scope::from_long(macos),
        Some(environment::Scope::Macos)
    );
    observed.browser = None;
    assert!(fingerprint_for(false, macos, &observed).is_none());
    assert!(fingerprint_for(false, "full verification", &observed).is_none());
    observed.browser = Some("browser".into());
    let mac_fingerprint =
        fingerprint_for(false, macos, &observed).ok_or("macOS fingerprint missing")?;
    observed.playwright_raw = "missing".into();
    assert!(fingerprint_for(false, macos, &observed).is_none());
    observed.browser = None;
    assert!(fingerprint_for(false, docs, &observed).is_some());
    observed.browser = Some("browser".into());
    observed.playwright_raw = "Version 1.65.1".into();
    assert_ne!(
        Some(mac_fingerprint),
        fingerprint_for(false, macos, &observed)
    );
    let tree = "a".repeat(40);
    let other = "b".repeat(40);
    let dir = tempfile::tempdir()?;
    let marker = dir.path().join(&tree[..2]);
    let env = "os=linux;arch=x86_64;rustc=1.100.1;cargo=1.100.1;node=26.14.0;npm=11.21.3;lake=4.36.0;playwright=1.65.2;awiki=0.8.0;shear=1.14.1;deny=0.22.3;elan=4.5.0;tlc=aaaaaaaaaaaaaaaa;nose=bbbbbbbbbbbbbbbb;env=cccccccccccccccc;bwrap=0.6.1;strace=5.16;java=17.0.21.1;chromium=dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
    fs::write(
        &marker,
        format!("{tree}\nfp1\n123\nfull verification\n{env}\n"),
    )?;
    let saved = read_marker(dir.path(), &tree).ok_or("missing marker")?;
    assert_eq!(saved.tree, tree);
    assert_eq!(saved.fingerprint, "fp1");
    assert_eq!(saved.millis, "123");
    assert_eq!(saved.scope, "full verification");
    assert_eq!(saved.environment, env);
    let receipts = dir.path().join("receipts");
    fs::write(&receipts, "unavailable")?;
    assert!(
        record_in(
            dir.path(),
            &receipts,
            &tree,
            "fp1",
            123,
            "full verification",
            env
        )
        .is_err()
    );
    fs::remove_file(&receipts)?;
    fs::create_dir(&receipts)?;
    assert!(!matching_receipt(&receipts, &tree, &saved));
    let digest = receipt_text(&tree, env, "full verification", 123)?;
    let address = receipt_key(&tree, &digest)?;
    fs::write(receipts.join(&address), "corrupt")?;
    assert!(!matching_receipt(&receipts, &tree, &saved));

    fs::write(receipts.join(&address), digest.replace("123", "124"))?;
    assert!(!matching_receipt(&receipts, &tree, &saved));
    fs::write(
        receipts.join(&address),
        receipt_text(
            &tree,
            &env.replace("linux", "macos"),
            "full verification",
            123,
        )?,
    )?;
    assert!(!matching_receipt(&receipts, &tree, &saved));
    record_in(
        dir.path(),
        &receipts,
        &tree,
        "fp1",
        123,
        "full verification",
        env,
    )?;
    assert!(matching_receipt(&receipts, &tree, &saved));
    assert_eq!(fs::read_to_string(receipts.join(&address))?, digest);
    assert_eq!(
        fs::read_to_string(&marker)?,
        format!("{tree}\nfp1\n123\nfull verification\n{env}\n")
    );
    let long_scope = full_scope().to_owned();
    assert_eq!(
        environment::Scope::from_long(&long_scope),
        Some(if cfg!(target_os = "linux") {
            environment::Scope::Full
        } else {
            environment::Scope::Macos
        })
    );
    assert_eq!(
        environment::Scope::from_long(scope_for("linux")),
        Some(environment::Scope::Full)
    );
    assert_eq!(
        environment::Scope::from_long(scope_for("macos")),
        Some(environment::Scope::Macos)
    );
    assert!(reuse_ok(
        &saved.tree,
        &tree,
        &saved.fingerprint,
        "fp1",
        true,
        true
    ));
    carry_case()?;
    assert!(
        !reuse_ok(&saved.tree, &other, &saved.fingerprint, "fp1", true, true),
        "tree mismatch"
    );
    assert!(
        !reuse_ok(&saved.tree, &tree, &saved.fingerprint, "fp2", true, true),
        "environment mismatch"
    );
    let manifest = br#"{"browsers":[{"name":"chromium","revision":"4"},{"name":"chromium-headless-shell","revision":"5"}]}"#;
    let shell = environment::shell_path(dir.path().to_owned(), manifest)?;
    assert_eq!(shell, dir.path().join("chromium_headless_shell-5"));
    fs::create_dir(&shell)?;
    let executable = shell.join("chrome-headless-shell");
    let observe = || environment::browser_key(&shell);
    fs::write(&executable, "old")?;
    let original = observe()?;
    fs::write(&executable, "new")?;
    assert_ne!(original, observe()?);
    let second_root = tempfile::tempdir()?;
    let second_shell = second_root.path().join("chromium_headless_shell-5");
    fs::create_dir(&second_shell)?;
    fs::write(second_shell.join("chrome-headless-shell"), "new")?;
    assert_eq!(
        observe()?,
        environment::browser_key(&second_shell)?,
        "browser key must be path-free"
    );
    let cli = dir.path().join("ac-test-playwright");
    let path = cli.to_str().ok_or("invalid fixture path")?;
    let inputs = |browser| environment::playwright_inputs(path, browser, || Ok(shell.clone()));
    let version = "Version 1.2.3".to_owned();
    let fixture_program = std::env::current_exe()?;
    let install = || std::os::unix::fs::symlink(&fixture_program, &cli);
    install()?;
    assert_eq!(inputs(true)?, (version.clone(), Some(observe()?)));
    assert_eq!(inputs(false)?, (version.clone(), None));
    fs::remove_file(&cli)?;
    assert!(inputs(false).is_err() && inputs(true).is_err());
    fs::write(&cli, "unusable package")?;
    assert!(inputs(false).is_err());
    fs::remove_file(&cli)?;
    install()?;
    fs::remove_file(&executable)?;
    assert_ne!(observe()?, original);
    fs::remove_dir(&shell)?;
    assert!(inputs(true).is_err());
    assert_eq!(inputs(false)?, (version, None));
    Ok(())
}

fn carry_case() -> Result {
    let repo = tempfile::tempdir()?;
    let at = |args: &[&str]| output(command("git").current_dir(repo.path()).args(args));
    at(&["init", "-q"])?;
    let tree = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    let digest = "a".repeat(64);
    let text = &format!("{tree}\n{digest}\n123\n");
    carry_in(repo.path(), tree, text)?;
    assert_eq!(
        at(&[
            "cat-file",
            "blob",
            &format!("refs/ac-verify/{tree}-{digest}")
        ])?,
        text.trim_end()
    );
    Ok(())
}
