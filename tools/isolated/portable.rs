use std::{
    env,
    ffi::OsString,
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const GUARDED: [&str; 3] = ["ac", "overlord", "tmux"];
const KEPT: [&str; 3] = ["CI", "RUST_TEST_THREADS", "RUST_BACKTRACE"];

pub struct Portable {
    command: Command,
    root: PathBuf,
}

impl Drop for Portable {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Portable {
    pub fn command(&mut self) -> &mut Command {
        &mut self.command
    }
}

fn unique_root() -> io::Result<PathBuf> {
    let temporary = env::temp_dir();
    let short = Path::new("/tmp");
    let base = if short.is_dir() {
        short.to_path_buf()
    } else {
        temporary
    };
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = base.join(format!("ac-isolated-{pid}-{nanos}"));
    fs::create_dir(&root)?;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    Ok(root)
}

fn path_in(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    path
}

fn find_node() -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join("node"))
        .find(|path| path.is_file())
}

fn browser_root() -> Option<PathBuf> {
    match env::var_os("PLAYWRIGHT_BROWSERS_PATH").filter(|v| !v.is_empty()) {
        Some(value) => Some(PathBuf::from(value)),
        None => env::home_dir().map(|home| {
            if cfg!(target_os = "macos") {
                home.join("Library/Caches/ms-playwright")
            } else {
                home.join(".cache/ms-playwright")
            }
        }),
    }
}

fn false_bin() -> &'static str {
    if Path::new("/usr/bin/false").is_file() {
        "/usr/bin/false"
    } else {
        "/bin/false"
    }
}

fn git(root: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!("git {} failed", args.join(" "))));
    }
    Ok(out.stdout)
}

fn revision(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git").arg("-C").arg(root).args(args).output();
    match out {
        Ok(out) if out.status.success() => out.stdout,
        _ => b"unborn".to_vec(),
    }
}

fn checkout_state(root: &Path) -> io::Result<Vec<u8>> {
    let mut state = revision(root, &["rev-parse", "--verify", "-q", "HEAD"]);
    state.push(0);
    state.extend(revision(
        root,
        &["rev-parse", "--verify", "-q", "HEAD^{tree}"],
    ));
    state.push(0);
    for args in [
        &[
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=all",
        ][..],
        &["diff", "--binary", "--no-ext-diff"][..],
        &["diff", "--cached", "--binary", "--no-ext-diff"][..],
    ] {
        state.extend(git(root, args)?);
        state.push(0);
    }
    let others = git(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for name in others
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let relative = Path::new(std::ffi::OsStr::from_bytes(name));
        state.extend(name);
        state.push(0);
        let path = root.join(relative);
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            state.push(b'L');
            state.extend(fs::read_link(&path)?.into_os_string().into_vec());
        } else if meta.is_file() {
            state.push(b'F');
            state.extend(fs::read(&path)?);
        } else {
            state.push(b'O');
            state.extend(meta.len().to_le_bytes());
        }
        state.push(0);
    }
    Ok(state)
}

pub fn new(mut args: impl Iterator<Item = OsString>) -> io::Result<Portable> {
    let program = args
        .next()
        .ok_or_else(|| io::Error::other("usage: target/isolated COMMAND [ARG...]"))?;
    let private = unique_root()?;
    let home = path_in(&private, "home");
    let tmp = path_in(&private, "tmp");
    let config = path_in(&private, "config");
    let data = path_in(&private, "data");
    let state = path_in(&private, "state");
    let cache = path_in(&private, "cache");
    let runtime = path_in(&private, "run");
    let guard = path_in(&private, "guard");
    fs::set_permissions(&guard, fs::Permissions::from_mode(0o755))?;
    for client in GUARDED {
        symlink(false_bin(), guard.join(client))?;
    }
    if let Some(node) = find_node() {
        symlink(&node, guard.join("node"))?;
    }
    let browsers = browser_root();
    let lease_fd = env::var("AC_VERIFY_LEASE_FD")
        .ok()
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|fd| *fd > 2);
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd.env_clear();
    for key in KEPT {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.env("LANG", "C.UTF-8")
        .env("HOME", &home)
        .env("TMPDIR", &tmp)
        .env("TMP", &tmp)
        .env("TEMP", &tmp)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_DATA_HOME", &data)
        .env("XDG_STATE_HOME", &state)
        .env("XDG_CACHE_HOME", &cache)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("PATH", format!("{}:/usr/bin:/bin", guard.display()))
        .stdin(Stdio::null());
    if let Some(browsers) = browsers {
        cmd.env("PLAYWRIGHT_BROWSERS_PATH", browsers);
    }
    if let Some(fd) = lease_fd {
        unsafe {
            cmd.pre_exec(move || {
                rustix_close(fd);
                Ok(())
            });
        }
    }
    Ok(Portable {
        command: cmd,
        root: private,
    })
}

fn rustix_close(fd: i32) {
    unsafe extern "C" {
        fn close(fd: i32) -> i32;
    }
    unsafe {
        close(fd);
    }
}

pub fn entry() -> Option<io::Result<()>> {
    let mut args: Vec<OsString> = env::args_os().skip(1).collect();
    let explicit = args.first().is_some_and(|arg| arg == "--portable");
    if explicit {
        args.remove(0);
    }
    if !explicit && cfg!(target_os = "linux") {
        return None;
    }
    if args.is_empty() {
        return Some(Err(io::Error::other(
            "usage: target/isolated COMMAND [ARG...]",
        )));
    }
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return Some(Err(error)),
    };
    let root = exe
        .parent()
        .and_then(|parent| parent.parent())
        .unwrap()
        .to_owned();
    Some(run(&root, args))
}

pub fn run(root: &Path, args: Vec<OsString>) -> io::Result<()> {
    let before = checkout_state(root)?;
    let mut portable = new(args.into_iter())?;
    let status = portable.command().spawn()?.wait()?;
    let after = checkout_state(root)?;
    if before != after {
        return Err(io::Error::other("portable command changed the checkout"));
    }
    if !status.success() {
        return Err(io::Error::other(format!(
            "isolated command exited with {status}"
        )));
    }
    drop(portable);
    Ok(())
}
