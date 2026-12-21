use super::*;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = env::temp_dir().join(format!("portable-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn isolated() -> Command {
    Command::new(env::current_exe().unwrap().with_file_name("isolated"))
}

fn link_executable(path: &Path, target: &str) {
    std::os::unix::fs::symlink(target, path).unwrap();
}

fn copied_output(command: &mut Command) -> std::process::Output {
    for _ in 0..100 {
        match command.output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            result => return result.unwrap(),
        }
    }
    panic!("copied fixture executable stayed busy");
}

#[test]
fn portable_injects_private_product_configuration() {
    let base = Temp::new("config");
    let operator_home = base.path().join("operator-home");
    let operator_store = base.path().join("operator-store");
    let settings = operator_home.join(".config/agent-company/workspace.env");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, "OPERATOR").unwrap();
    fs::create_dir_all(&operator_store).unwrap();
    fs::write(operator_store.join("journal.sqlite3"), "operator").unwrap();
    let browsers = base.path().join("browsers");
    fs::create_dir_all(&browsers).unwrap();
    let tools = base.path().join("tools");
    fs::create_dir_all(&tools).unwrap();
    link_executable(&tools.join("portable-secret-tool"), "/bin/echo");
    let script = r#"
printf 'HOME=%s\n' "$HOME"
printf 'TMPDIR=%s\n' "$TMPDIR"
printf 'TMP=%s\n' "$TMP"
printf 'TEMP=%s\n' "$TEMP"
printf 'XDG_CONFIG_HOME=%s\n' "$XDG_CONFIG_HOME"
printf 'XDG_DATA_HOME=%s\n' "$XDG_DATA_HOME"
printf 'XDG_STATE_HOME=%s\n' "$XDG_STATE_HOME"
printf 'XDG_CACHE_HOME=%s\n' "$XDG_CACHE_HOME"
printf 'XDG_RUNTIME_DIR=%s\n' "$XDG_RUNTIME_DIR"
printf 'PATH=%s\n' "$PATH"
printf 'PLAYWRIGHT_BROWSERS_PATH=%s\n' "$PLAYWRIGHT_BROWSERS_PATH"
printf 'LANG=%s\n' "$LANG"
printf 'RUST_TEST_THREADS=%s\n' "$RUST_TEST_THREADS"
printf 'RUST_BACKTRACE=%s\n' "$RUST_BACKTRACE"
printf 'CI=%s\n' "$CI"
for key in AC_STORE AC_SETTINGS OVERLORD_CONFIG_DIR OVERLORD_SOCK TMUX TMUX_PANE AC_BIND AC_OVERLORD AC_OVERLORD_PAGE; do
  eval "present=\${$key+x}"
  if [ -n "$present" ]; then printf 'LEAK=%s\n' "$key"; fi
done
if [ -e "$HOME/.config/agent-company/workspace.env" ]; then printf 'LEAK=operator-file\n'; fi
if command -v portable-secret-tool >/dev/null 2>&1; then printf 'LEAK=operator-path\n'; fi
printf 'created' > "$HOME/created"
"#;
    let output = isolated()
        .arg("--portable")
        .env("HOME", &operator_home)
        .env("AC_STORE", &operator_store)
        .env("AC_SETTINGS", &settings)
        .env("OVERLORD_CONFIG_DIR", operator_home.join("overlord"))
        .env("OVERLORD_SOCK", operator_home.join("overlord.sock"))
        .env("TMUX", "/tmp/operator-tmux")
        .env("TMUX_PANE", "%42")
        .env("XDG_CONFIG_HOME", operator_home.join(".config"))
        .env("XDG_DATA_HOME", operator_home.join(".local/share"))
        .env("XDG_STATE_HOME", operator_home.join(".local/state"))
        .env("XDG_CACHE_HOME", operator_home.join(".cache"))
        .env("XDG_RUNTIME_DIR", operator_home.join("run"))
        .env("AC_BIND", "127.0.0.1:4817")
        .env("AC_OVERLORD", "http://127.0.0.1:7378")
        .env("AC_OVERLORD_PAGE", "https://operator.test")
        .env("PLAYWRIGHT_BROWSERS_PATH", &browsers)
        .env("RUST_TEST_THREADS", "3")
        .env("RUST_BACKTRACE", "1")
        .env("CI", "true")
        .env("PATH", format!("{}:/usr/bin:/bin", tools.display()))
        .arg("/bin/sh")
        .arg("-c")
        .arg(script)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(!stdout.contains("LEAK="), "{stdout}");
    let map: Vec<(&str, &str)> = stdout.lines().filter_map(|l| l.split_once('=')).collect();
    let get = |key: &str| {
        map.iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| *value)
            .unwrap_or("")
    };
    let home = PathBuf::from(get("HOME"));
    let root = home.parent().unwrap().to_path_buf();
    assert!(!home.starts_with(&operator_home), "{stdout}");
    assert_eq!(home.file_name().unwrap(), "home");
    for key in ["TMPDIR", "TMP", "TEMP"] {
        assert!(Path::new(get(key)).starts_with(&root), "{key}: {stdout}");
    }
    for key in [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "XDG_RUNTIME_DIR",
    ] {
        assert!(Path::new(get(key)).starts_with(&root), "{key}: {stdout}");
    }
    assert!(
        get("PATH").starts_with(&format!("{}/guard:", root.display())),
        "{stdout}"
    );
    assert!(get("PATH").ends_with(":/usr/bin:/bin"), "{stdout}");
    assert_eq!(get("PLAYWRIGHT_BROWSERS_PATH"), browsers.to_str().unwrap());
    assert_eq!(get("LANG"), "C.UTF-8");
    assert_eq!(get("RUST_TEST_THREADS"), "3");
    assert_eq!(get("RUST_BACKTRACE"), "1");
    assert_eq!(get("CI"), "true");
    assert_eq!(fs::read_to_string(&settings).unwrap(), "OPERATOR");
    assert_eq!(
        fs::read_to_string(operator_store.join("journal.sqlite3")).unwrap(),
        "operator"
    );
    assert!(!operator_home.join("created").exists());
    assert!(!root.exists(), "private root must be removed: {root:?}");
}

#[test]
fn portable_browser_root_defaults_to_platform_cache() {
    let base = Temp::new("browsers");
    let operator_home = base.path().join("operator-home");
    fs::create_dir_all(&operator_home).unwrap();
    let output = isolated()
        .arg("--portable")
        .env("HOME", &operator_home)
        .env_remove("PLAYWRIGHT_BROWSERS_PATH")
        .arg("/bin/sh")
        .arg("-c")
        .arg("printf '%s' \"$PLAYWRIGHT_BROWSERS_PATH\"")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let expected = if cfg!(target_os = "macos") {
        operator_home.join("Library/Caches/ms-playwright")
    } else {
        operator_home.join(".cache/ms-playwright")
    };
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected.to_str().unwrap()
    );
}

#[test]
fn portable_guard_shadows_installed_clients_and_exposes_node() {
    let base = Temp::new("guard");
    let tools = base.path().join("tools");
    fs::create_dir_all(&tools).unwrap();
    link_executable(&tools.join("node"), "/bin/sh");
    link_executable(&tools.join("portable-secret-tool"), "/bin/echo");
    let script = r#"
printf 'NODE=%s\n' "$(command -v node)"
node && echo node-ok
ac --version >/dev/null 2>&1 || echo ac-blocked
tmux -V >/dev/null 2>&1 || echo tmux-blocked
overlord --version >/dev/null 2>&1 || echo overlord-blocked
command -v portable-secret-tool >/dev/null 2>&1 || echo no-secret
"#;
    let output = isolated()
        .arg("--portable")
        .env("PATH", format!("{}:/usr/bin:/bin", tools.display()))
        .arg("/bin/sh")
        .arg("-c")
        .arg(script)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(stdout.contains("/guard/node"), "{stdout}");
    for expected in [
        "node-ok",
        "ac-blocked",
        "tmux-blocked",
        "overlord-blocked",
        "no-secret",
    ] {
        assert!(stdout.contains(expected), "{expected}: {stdout}");
    }
}

#[test]
fn portable_refuses_checkout_changes() {
    let base = Temp::new("checkout");
    let repo = base.path().join("repo");
    fs::create_dir_all(repo.join("target")).unwrap();
    let git = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(git.success());
    let source = env::current_exe().unwrap().with_file_name("isolated");
    let binary = repo.join("target/isolated");
    fs::copy(&source, &binary).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
    let output = copied_output(
        Command::new(&binary)
            .arg("--portable")
            .arg("/bin/sh")
            .arg("-c")
            .arg("echo changed > changed")
            .current_dir(&repo),
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("changed the checkout"), "{stderr}");
    assert_eq!(
        fs::read_to_string(repo.join("changed")).unwrap(),
        "changed\n"
    );
}

fn copy_isolated(repo: &Path) -> PathBuf {
    let target = repo.join("target");
    fs::create_dir_all(&target).unwrap();
    let source = env::current_exe().unwrap().with_file_name("isolated");
    let binary = target.join("isolated");
    fs::copy(source, &binary).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
    binary
}

#[test]
fn portable_refuses_dirty_tracked_rewrite_without_status_change() {
    let base = Temp::new("rewrite");
    let repo = base.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Fixture"]);
    git(&["config", "user.email", "fixture"]);
    fs::write(repo.join("tracked"), "original\n").unwrap();
    git(&["add", "tracked"]);
    git(&["commit", "-qm", "base"]);
    fs::write(repo.join("tracked"), "dirty\n").unwrap();
    let binary = copy_isolated(&repo);
    let output = copied_output(
        Command::new(&binary)
            .arg("--portable")
            .arg("/bin/sh")
            .arg("-c")
            .arg("echo overwritten > tracked")
            .current_dir(&repo),
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("changed the checkout"), "{stderr}");
    assert_eq!(
        fs::read_to_string(repo.join("tracked")).unwrap(),
        "overwritten\n"
    );
}

#[test]
fn portable_requires_a_checkout_baseline() {
    let base = Temp::new("nobaseline");
    let repo = base.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let binary = copy_isolated(&repo);
    let output = copied_output(
        Command::new(&binary)
            .arg("--portable")
            .arg("/usr/bin/true")
            .current_dir(&repo),
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Test isolation failed"), "{stderr}");
}

#[test]
fn portable_uses_short_root_despite_long_incoming_tempdir() {
    let base = Temp::new("longtmp");
    let long = base.path().join("x".repeat(80));
    fs::create_dir_all(&long).unwrap();
    let output = isolated()
        .arg("--portable")
        .env("TMPDIR", &long)
        .env("TMP", &long)
        .env("TEMP", &long)
        .arg("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s\n%s' "$HOME" "$TMPDIR""#)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{stdout}");
    assert!(lines[0].starts_with("/tmp/ac-isolated-"), "{stdout}");
    assert!(lines[0].len() < 90, "{stdout}");
    assert!(
        lines[1].starts_with(lines[0].strip_suffix("/home").unwrap()),
        "{stdout}"
    );
    assert!(!lines[0].starts_with(long.to_str().unwrap()), "{stdout}");
}

#[test]
fn portable_refuses_clean_to_clean_commit_change() {
    let base = Temp::new("cleancommit");
    let repo = base.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Fixture"]);
    git(&["config", "user.email", "fixture"]);
    fs::write(repo.join("tracked"), "first\n").unwrap();
    git(&["add", "tracked"]);
    git(&["commit", "-qm", "first"]);
    let binary = copy_isolated(&repo);
    let output = copied_output(
        Command::new(&binary)
            .arg("--portable")
            .arg("/bin/sh")
            .arg("-c")
            .arg("echo second > tracked && git add tracked && git commit -qm second")
            .current_dir(&repo),
    );
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("changed the checkout"), "{stderr}");
}

#[test]
fn portable_checkout_snapshot_handles_untracked_symlinks() {
    let base = Temp::new("symlink");
    let repo = base.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(status.success());
    std::os::unix::fs::symlink("missing-target", repo.join("dangling")).unwrap();
    let binary = copy_isolated(&repo);
    let output = copied_output(
        Command::new(&binary)
            .arg("--portable")
            .arg("/usr/bin/true")
            .current_dir(&repo),
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn portable_failure_is_named_and_private_root_is_removed() {
    let output = isolated()
        .arg("--portable")
        .arg("/bin/sh")
        .arg("-c")
        .arg("printf 'ROOT=%s\\n' \"$(dirname \"$HOME\")\"; exit 7")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Test isolation failed"), "{stderr}");
    assert!(stderr.contains("isolated command exited with"), "{stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let root = stdout.trim().strip_prefix("ROOT=").unwrap();
    assert!(!Path::new(root).exists(), "{stdout}");
}
