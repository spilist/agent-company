//! Linux test launcher. The namespace enforces separation even when a syscall
//! uses an indirect name the diagnostic below cannot recognize.
use std::collections::HashSet;
use std::env;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn close(fd: i32) -> i32;
}

#[path = "isolated/portable.rs"]
mod portable;
#[cfg(test)]
#[path = "isolated/portable_tests.rs"]
mod portable_tests;
#[cfg(test)]
#[path = "isolated/tests.rs"]
mod tests;

const CLIENTS: [&str; 3] = ["ac", "overlord", "tmux"];
const PRIVATE: &str = "/tmp/home";

fn require(path: &str) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if !Path::new(path)
        .metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    {
        return Err(io::Error::other(format!("test isolation requires {path}")));
    }
    Ok(())
}

fn readonly(cmd: &mut Command, path: &Path, targets: &Targets) -> io::Result<()> {
    targets.check_mount(path)?;
    cmd.arg("--ro-bind").arg(path).arg(path);
    Ok(())
}

fn shared_modules(cmd: &mut Command, targets: &Targets) -> io::Result<()> {
    let local = targets.root.join("web/node_modules");
    let mut mounts = Vec::new();
    if local.is_symlink() {
        if let Ok(target) = local.canonicalize() {
            mounts.push(target);
        }
    } else if local.is_dir() {
        for entry in std::fs::read_dir(&local)? {
            let entry = entry?;
            if entry.file_type()?.is_symlink()
                && let Ok(target) = entry.path().canonicalize()
                && let Some(parent) = target.parent()
                && parent != local
                && !mounts.iter().any(|path| path == parent)
            {
                mounts.push(parent.to_path_buf());
            }
        }
    }
    for path in mounts {
        readonly(cmd, &path, targets)?;
    }
    Ok(())
}

fn bind_node(cmd: &mut Command, targets: &Targets) -> io::Result<()> {
    if let Some(node) = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join("node"))
        .find(|file| file.is_file())
    {
        targets.check_mount(&node)?;
        cmd.arg("--ro-bind").arg(node).arg("/guard/node");
    }
    Ok(())
}

fn browser(cmd: &mut Command, targets: &Targets) -> io::Result<()> {
    let root = &targets.root;
    let build = root.join("web/build");
    cmd.arg("--tmpfs").arg(&build);
    readonly(cmd, &build.join("company.json"), targets)?;
    let results = root.join("target/web-test-results");
    if results.is_symlink() || root.join("target").is_symlink() {
        return Err(io::Error::other(
            "test isolation refused redirected Playwright output",
        ));
    }
    std::fs::create_dir_all(&results)?;
    cmd.arg("--bind").arg(&results).arg(&results);
    let browsers = env::var_os("PLAYWRIGHT_BROWSERS_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| targets.home.join(".cache/ms-playwright"));
    targets.check_mount(&browsers)?;
    cmd.env("PLAYWRIGHT_BROWSERS_PATH", "/browsers")
        .arg("--ro-bind")
        .arg(browsers)
        .arg("/browsers");
    Ok(())
}

fn sandbox(targets: &Targets) -> io::Result<Command> {
    let root = &targets.root;
    require("/usr/bin/bwrap")?;
    require("/usr/bin/strace")?;
    let cwd = env::current_dir()?;
    let mut cmd = Command::new("/usr/bin/bwrap");
    if let Some(fd) = env::var("AC_VERIFY_LEASE_FD")
        .ok()
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|fd| *fd > 2)
    {
        // SAFETY: close is async-signal-safe and runs in the child before exec.
        unsafe {
            cmd.pre_exec(move || {
                close(fd);
                Ok(())
            });
        }
    }
    cmd.env_clear()
        .env("HOME", PRIVATE)
        .env("PATH", "/guard:/usr/bin:/bin")
        .env("LANG", "C.UTF-8")
        .args([
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--dir",
            PRIVATE,
            "--chdir",
        ])
        .arg(&cwd);
    for key in ["CI", "RUST_TEST_THREADS", "RUST_BACKTRACE"] {
        if let Some(value) = env::var_os(key) {
            cmd.env(key, value);
        }
    }
    for path in ["/usr", "/etc", "/bin", "/sbin", "/lib", "/lib64"] {
        if Path::new(path).exists() {
            readonly(&mut cmd, Path::new(path), targets)?;
        }
    }
    readonly(&mut cmd, root, targets)?;
    shared_modules(&mut cmd, targets)?;
    bind_node(&mut cmd, targets)?;
    if root.join(".worker").is_dir() {
        cmd.arg("--tmpfs").arg(root.join(".worker"));
    }
    if root.join(".git").is_file() {
        let git = Command::new("git")
            .current_dir(root)
            .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
            .output()?;
        let path = Path::new(std::str::from_utf8(&git.stdout).unwrap_or_default().trim());
        if !git.status.success() || !path.is_absolute() {
            return Err(io::Error::other("could not locate worktree Git metadata"));
        }
        readonly(&mut cmd, path, targets)?;
    }
    for client in CLIENTS {
        cmd.args(["--ro-bind", "/usr/bin/false"])
            .arg(format!("/guard/{client}"));
    }
    if cwd == root.join("web") {
        browser(&mut cmd, targets)?;
    }
    cmd.args([
        "--remount-ro",
        "/",
        "--",
        "/usr/bin/strace",
        "-f",
        "-q",
        "--seccomp-bpf",
        "-s",
        "4096",
        "-e",
        "trace=%file,connect",
        "-o",
        "/proc/self/fd/1",
        "--",
    ])
    .arg(root.join("target/test-output"));
    Ok(cmd)
}

struct Targets {
    root: PathBuf,
    home: PathBuf,
    live: Vec<PathBuf>,
    paths: Vec<PathBuf>,
    ports: Vec<u16>,
}

impl Targets {
    fn new(root: PathBuf, home: PathBuf) -> io::Result<Self> {
        let mut paths = vec!["/run/user".into(), "/var/run/user".into()];
        let mut live = vec![
            home.join(".config"),
            home.join(".codex"),
            home.join(".claude"),
            home.join(".config/agent-company"),
            home.join(".config/overlord"),
            home.join(".local/share/agent-company"),
        ];
        for name in [
            ".cargo/bin/ac",
            ".local/bin/ac",
            ".local/bin/tmux",
            ".local/bin/overlord",
        ] {
            paths.push(home.join(name));
            paths.push(Path::new(PRIVATE).join(name));
        }
        for name in [
            ".config/agent-company",
            ".config/overlord",
            ".local/share/agent-company",
        ] {
            paths.push(Path::new(PRIVATE).join(name));
        }
        for key in [
            "AC_STORE",
            "AC_SETTINGS",
            "OVERLORD_CONFIG_DIR",
            "OVERLORD_SOCK",
        ] {
            if let Some(path) = env::var_os(key).filter(|s| !s.is_empty()) {
                live.push(std::path::absolute(path)?);
            }
        }
        if let Ok(value) = env::var("TMUX")
            && value.starts_with('/')
        {
            live.push(value.split(',').next().unwrap().into());
        }
        if let Some(config) = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            live.extend([config.join("agent-company"), config.join("overlord")]);
        }
        paths.extend(live.iter().cloned());
        // Resolve aliases on the host, before any test can read from a bind.
        for path in &mut live {
            match path.canonicalize() {
                Ok(resolved) => *path = resolved,
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
        let mut ports = vec![4817, 7377, 7378];
        for key in ["AC_BIND", "AC_OVERLORD", "AC_OVERLORD_PAGE"] {
            if let Ok(value) = env::var(key) {
                let address = value
                    .split_once("://")
                    .map_or(value.as_str(), |(_, host)| host);
                if let Some(port) = address
                    .split('/')
                    .next()
                    .unwrap()
                    .rsplit_once(':')
                    .and_then(|(_, p)| p.parse::<u16>().ok())
                {
                    ports.push(port);
                }
            }
        }
        Ok(Self {
            root,
            home,
            live,
            paths,
            ports,
        })
    }

    fn check_mount(&self, source: &Path) -> io::Result<()> {
        let mount = source.canonicalize()?;
        for path in &self.live {
            if path.starts_with(&mount) || mount.starts_with(path) {
                return Err(io::Error::other(format!(
                    "refused operator path {} overlapping test mount {}",
                    path.display(),
                    mount.display()
                )));
            }
        }
        Ok(())
    }

    fn violation(&self, line: &str) -> Option<String> {
        if line.starts_with("connect(")
            && let Some((_, address)) = line.split_once("_port=htons(")
            && let Some((p, _)) = address.split_once(')')
            && p.parse().is_ok_and(|port| self.ports.contains(&port))
        {
            return Some(format!("service port {p}"));
        }
        let exec = line.starts_with("execve(") || line.starts_with("execveat(");
        // Only the first quoted exec field is the executable. Ignore argv.
        let fields = if exec { 1 } else { usize::MAX };
        for name in line
            .split('"')
            .skip(1)
            .step_by(2)
            .take(fields)
            .filter(|s| s.starts_with('/'))
        {
            let path = Path::new(name);
            let normalized;
            let path = if name.contains("/..") {
                normalized = path.components().fold(PathBuf::new(), |mut buf, part| {
                    if part == std::path::Component::ParentDir {
                        buf.pop();
                    } else {
                        buf.push(part);
                    }
                    buf
                });
                &normalized
            } else {
                path
            };
            if exec
                && let Some(dir) = path.parent()
                && ["/guard", "/usr/bin", "/usr/local/bin", "/bin"]
                    .iter()
                    .any(|d| dir == Path::new(d))
                && let Some(client) = path.file_name().and_then(|s| s.to_str())
                && CLIENTS.contains(&client)
            {
                return Some(format!("installed client {client}"));
            }
            if name.starts_with("/tmp/tmux-")
                || name.starts_with("/tmp/overlord")
                || self.paths.iter().any(|prefix| path.starts_with(prefix))
                || (path.starts_with(&self.home) && !path.starts_with(&self.root) && mutation(line))
            {
                return Some(path.display().to_string());
            }
        }
        None
    }
}

fn mutation(line: &str) -> bool {
    ["O_WRONLY", "O_RDWR", "O_CREAT", "O_TRUNC"]
        .iter()
        .any(|flag| line.contains(flag))
        || matches!(
            line.split_once('(')
                .and_then(|(call, _)| call.split_whitespace().last()),
            Some(
                "unlink"
                    | "unlinkat"
                    | "rename"
                    | "renameat"
                    | "renameat2"
                    | "mkdir"
                    | "mkdirat"
                    | "rmdir"
                    | "truncate"
                    | "creat"
                    | "chmod"
                    | "fchmodat"
                    | "link"
                    | "linkat"
                    | "symlink"
                    | "symlinkat"
            )
        )
}

fn audit(trace: impl BufRead, targets: Targets, exited: mpsc::Sender<()>) -> io::Result<()> {
    let mut leader = None;
    let mut completed = false;
    let mut refused = HashSet::new();
    for record in trace.split(b'\n') {
        let bytes = record?;
        let line = String::from_utf8_lossy(&bytes);
        let Some((pid, body)) = line.split_once(' ') else {
            continue;
        };
        let call = body.trim_start();
        if leader.is_none() && call.starts_with("execve(") {
            leader = Some(pid.to_owned());
        }
        if leader.as_deref() == Some(pid) && call.starts_with("+++ ") {
            completed = call == "+++ exited with 0 +++";
            let _ = exited.send(());
        }
        if refused.len() < 16
            && let Some(target) = targets.violation(call)
            && refused.insert(target.clone())
        {
            // One write: the traced test shares this stream and would split a line sent in parts.
            let line = format!("Test isolation refused {target}\n");
            let _ = io::stderr().write_all(line.as_bytes());
        }
    }
    if !completed {
        return Err(io::Error::other(
            "incomplete strace output or unsuccessful test",
        ));
    }
    if !refused.is_empty() {
        return Err(io::Error::other("test attempted to access operator state"));
    }
    Ok(())
}

fn local_targets() -> io::Result<Targets> {
    let exe = env::current_exe()?;
    let root = exe.parent().unwrap().parent().unwrap().to_owned();
    let home = env::home_dir().ok_or_else(|| io::Error::other("missing HOME"))?;
    Targets::new(root, home)
}

fn run() -> io::Result<()> {
    let mut args = env::args_os().skip(1).peekable();
    let explicit = args
        .peek()
        .is_some_and(|arg| arg == std::ffi::OsStr::new("--portable"));
    if explicit {
        args.next();
    }
    if args.peek().is_none() {
        return Err(io::Error::other("usage: target/isolated COMMAND [ARG...]"));
    }
    let root = env::current_exe()?
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    if explicit || !cfg!(target_os = "linux") {
        return portable::run(&root, args.collect());
    }
    let targets = local_targets()?;
    const LIMIT: Duration = Duration::from_secs(20 * 60);
    supervise(sandbox(&targets)?.args(args), targets, LIMIT)
}

const GRACE: Duration = Duration::from_secs(3);

fn wait_until(child: &mut Child, deadline: Instant) -> io::Result<Option<ExitStatus>> {
    loop {
        let status = child.try_wait()?;
        if status.is_some() || Instant::now() >= deadline {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn supervise(cmd: &mut Command, targets: Targets, limit: Duration) -> io::Result<()> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?;
    let mut deadline = Instant::now() + limit;
    let trace = BufReader::new(child.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || audit(trace, targets, tx));
    let mut failure = format!("sandbox timed out after {limit:?} before traced test exit");
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(()) => {
                deadline = deadline.min(Instant::now() + GRACE);
                failure = "processes still running after the test exited".into();
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(status) = wait_until(&mut child, deadline.min(Instant::now() + GRACE))?
                {
                    return finish(status, reader.join().unwrap());
                }
                failure = "sandbox still running after trace closed".into();
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
        }
    }
    child
        .kill()
        .map_err(|e| io::Error::other(format!("{failure}: killing sandbox: {e}")))?;
    if wait_until(&mut child, Instant::now() + GRACE)?.is_none() {
        return Err(io::Error::other(format!(
            "{failure}: sandbox did not exit after kill"
        )));
    }
    Err(io::Error::other(failure))
}

fn finish(status: ExitStatus, audit: io::Result<()>) -> io::Result<()> {
    if !status.success() {
        return Err(io::Error::other(format!("sandbox exited with {status}")));
    }
    audit
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = io::stderr().write_all(format!("Test isolation failed: {e}\n").as_bytes());
            ExitCode::FAILURE
        }
    }
}
