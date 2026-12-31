//! Dependency preparation before ac and its formal tools have been built.
use std::{
    env, fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

use crate::process::{Result, command, git};
use std::io::Write;
#[path = "diagnostic.rs"]
mod diagnostic;
use diagnostic::{Collector, DRAIN};
use std::process::{Command, Stdio};

fn run(program: &str, args: &[&str]) -> Result {
    crate::process::run(command(program).args(args))
}

const MISSING: &str = "pnpm is not on PATH. Install it from https://pnpm.io/installation; package.json pins its version";

pub fn pnpm(dir: &str, args: &[&str]) -> Result<Command> {
    let mut cmd = command("pnpm");
    cmd.current_dir(dir).args(args);
    let path = cmd.get_envs().find(|(key, _)| *key == "PATH");
    if !path
        .and_then(|(_, value)| value)
        .is_some_and(|dirs| env::split_paths(dirs).any(|dir| dir.join("pnpm").is_file()))
    {
        return Err(MISSING.into());
    }
    Ok(cmd)
}

fn closed_failure_kind(detail: &str) -> &'static str {
    let text = detail.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
    if has(&[
        "no such file or directory",
        "os error 2)",
        "enoent",
        "not on path",
    ]) {
        "missing"
    } else if has(&["permission denied", "os error 13)", "eacces"]) {
        "denied"
    } else if has(&["no space left", "os error 28)", "enospc"]) {
        "space"
    } else if has(&["cannot allocate memory", "out of memory", "os error 12)"]) {
        "memory"
    } else if has(&[
        "fetch_fail",
        "econnreset",
        "etimedout",
        "enotfound",
        "econnrefused",
        "could not resolve host",
        "network",
        "timed out",
    ]) {
        "network"
    } else {
        "other"
    }
}

static RECORDED: AtomicBool = AtomicBool::new(false);

fn diagnostic(store: &Path, step: &str, code: Option<i32>, detail: &str) {
    use std::sync::Mutex;
    static LOCK: Mutex<()> = Mutex::new(());
    if let Ok(id) = env::var("INVOCATION_ID")
        && id.len() == 32
        && id.bytes().all(|c| c.is_ascii_hexdigit())
    {
        RECORDED.store(true, Ordering::Relaxed);
        let _guard = LOCK.lock().unwrap();
        let summary = store
            .join("runtime")
            .join(format!("landing-install-summary-{id}"));
        if let Ok(mut file) = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)
        {
            let status = code.map_or_else(|| "unknown".into(), |n| n.to_string());
            let _ = writeln!(file, "{step}\t{status}\t{}", closed_failure_kind(detail));
            let _ = file.sync_all();
        }
        let path = store
            .join("runtime")
            .join(format!("landing-install-diagnostic-{id}"));
        if let Ok(mut file) = fs::OpenOptions::new().append(true).create(true).open(path) {
            let _ = writeln!(
                file,
                "{step}: {}",
                detail.chars().take(150).collect::<String>()
            );
            let _ = file.sync_all();
        }
    }
}

fn diagnosed(cmd: &mut Command, step: &str, store: &Path) -> Result {
    cmd.stderr(Stdio::piped()).stdout(Stdio::piped());
    let mut child = cmd.spawn().inspect_err(|error| {
        diagnostic(store, step, None, &error.to_string());
    })?;
    let stderr = child.stderr.take().ok_or("missing stderr")?;
    let stdout = child.stdout.take().ok_or("missing stdout")?;
    let err_reader = Collector::start(stderr, io::stderr());
    let out_reader = Collector::start(stdout, io::stdout());
    let status = child.wait()?;
    let deadline = Instant::now() + DRAIN;
    let err = err_reader.finish_by(deadline);
    let out = out_reader.finish_by(deadline);
    if !status.success() {
        let detail = if err.1 || !out.1 && !err.0.is_empty() {
            &err.0
        } else {
            &out.0
        };
        let detail = if detail.is_empty() {
            format!("failed with {status}; no output")
        } else {
            detail.to_string()
        };
        diagnostic(store, step, status.code(), &detail);
        return Err(format!("{step} failed with {status}").into());
    }
    Ok(())
}

fn install_run(store: &Path, step: &str, program: &str, args: &[&str]) -> Result {
    diagnosed(command(program).args(args), step, store)
}

fn install_pnpm(store: &Path, dir: &str, args: &[&str]) -> Result {
    let step = format!("pnpm {}", args.join(" "));
    let mut cmd = pnpm(dir, args).inspect_err(|error| {
        diagnostic(store, &step, None, &error.to_string());
    })?;
    diagnosed(&mut cmd, &step, store)
}

pub fn own_tools() -> Result {
    if Path::new(".tools").is_symlink() {
        return Err(
            "A linked .tools would replace another checkout's hook. Run cargo xtask tools-share."
                .into(),
        );
    }
    Ok(())
}

pub fn tools_share() -> Result {
    let root = primary()?;
    if env::current_dir()? == root {
        return Err("This is the main checkout. Run cargo xtask bootstrap.".into());
    }
    let primary = root.join(".tools");
    let local = Path::new(".tools");
    if local.is_symlink() {
        fs::remove_file(local)?;
    }
    fs::create_dir_all(local)?;

    for dir in ["bin", "lib"] {
        let link = local.join(dir);
        if link.exists() && !link.is_symlink() {
            continue;
        }
        let source = primary.join(dir);
        if !source.is_dir() {
            return Err("Run cargo xtask bootstrap in the primary checkout first.".into());
        }
        if link.read_link().is_ok_and(|target| target == source) {
            continue;
        }
        if link.is_symlink() {
            fs::remove_file(&link)?;
        }
        symlink(source, link)?;
    }
    Ok(())
}

const INSTALL: [&str; 2] = ["install", "--frozen-lockfile"];

pub fn own(paths: &[&str]) -> Result {
    let root = env::current_dir()?.canonicalize()?;
    for path in paths.iter().map(Path::new) {
        let linked = match path.canonicalize() {
            Ok(real) => real != root.join(path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => path.is_symlink(),
            Err(e) => return Err(e.into()),
        };
        if linked {
            return Err(format!(
                "{} is reached through a link. Replace the link with this checkout's own directory.",
                path.display()
            )
            .into());
        }
    }
    Ok(())
}

fn foreign(modules: &Path) -> bool {
    modules.is_symlink()
        || modules.join(".package-lock.json").exists()
        || fs::read_dir(modules).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| fs::read_link(entry.path()).is_ok_and(|target| target.is_absolute()))
        })
}

pub fn packages(projects: &[&str]) -> Result {
    own(&["node_modules", "node_modules/.pnpm"])?;
    own(projects)?;
    fs::create_dir_all("node_modules")?;
    fs::write("node_modules/.gitignore", "*\n")?;
    let foreign: Vec<_> = projects
        .iter()
        .map(|project| Path::new(project).join("node_modules"))
        .filter(|dir| foreign(dir))
        .collect();
    if !foreign.is_empty() {
        crate::process::run(&mut pnpm(".", &["fetch"])?)?;
    }
    for dir in foreign {
        fs::remove_dir_all(dir)?;
    }
    let filters = projects
        .iter()
        .map(|project| format!("--filter=./{project}"));
    crate::process::run(pnpm(".", &INSTALL)?.args(filters))
}

pub fn web() -> Result {
    packages(&["web", "vendor/overlord"])
}

fn primary() -> Result<PathBuf> {
    Ok(Path::new(&git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ])?)
    .parent()
    .ok_or("Missing Git directory")?
    .to_owned())
}

fn clean(revision: &str) -> Result {
    if git(&["rev-parse", "HEAD"])? != revision || !git(&["status", "--porcelain"])?.is_empty() {
        return Err("Upgrade needs a clean checkout at the requested revision".into());
    }
    Ok(())
}

const STAGE: &str = ".tools/upgrade-stage";
const WEB: &str = ".tools/upgrade-stage/web";

fn together(first: impl FnOnce() -> Result, second: impl FnOnce() -> Result + Send) -> Result {
    std::thread::scope(|scope| {
        let other = scope.spawn(second);
        first().and(other.join().expect("Verification worker"))
    })
}

fn install(store: &Path, revision: &str) -> Result {
    install_run(
        store,
        "git archive",
        "git",
        &[
            "archive",
            "--output=.tools/upgrade-stage/source.tar",
            revision,
            "package.json",
            "pnpm-lock.yaml",
            "pnpm-workspace.yaml",
            "web",
            "vendor/overlord/package.json",
            "vendor/overlord/web",
        ],
    )?;
    install_run(
        store,
        "tar -xf",
        "tar",
        &["-xf", ".tools/upgrade-stage/source.tar", "-C", STAGE],
    )?;
    install_run(
        store,
        "cargo xtask bootstrap-tools",
        "cargo",
        &["xtask", "bootstrap-tools"],
    )?;
    together(
        || install_pnpm(store, STAGE, &INSTALL),
        || {
            diagnosed(
                command("cargo").args(["xtask", "formal"]),
                "formal verification",
                store,
            )
        },
    )?;
    install_run(
        store,
        "cargo xtask context-hook-build",
        "cargo",
        &["xtask", "context-hook-build"],
    )?;
    together(
        || {
            diagnosed(
                command("cargo").args(["build", "--release", "--locked", "-p", "ac-cli"]),
                "cargo build",
                store,
            )
        },
        || install_pnpm(store, WEB, &["run", "workspace"]),
    )?;
    clean(revision)?;
    let settings = location("AC_SETTINGS", ".config/agent-company/workspace.env")?;
    let endpoint = env::var("AC_UPGRADE_ENDPOINT")
        .ok()
        .filter(|endpoint| !endpoint.is_empty());
    let mut upgrade = vec![
        "workspace",
        "upgrade",
        store.to_str().ok_or("Invalid store path")?,
        settings.to_str().ok_or("Invalid settings path")?,
        ".tools/upgrade-stage/web/dist/workspace",
        revision,
    ];
    if let Some(endpoint) = endpoint.as_deref() {
        upgrade.push(endpoint);
    }
    diagnosed(
        command("target/release/ac")
            .args(&upgrade)
            .env("AC_UPGRADE_MARKER_EXTERNAL", "1"),
        "workspace upgrade",
        store,
    )?;
    if fs::read_to_string(store.join("runtime/current/revision"))?.trim_end() != revision {
        return Err("Installed revision differs from the upgrade target".into());
    }
    Ok(())
}

fn location(name: &str, default: &str) -> Result<PathBuf> {
    match env::var_os(name).filter(|s| !s.is_empty()) {
        Some(path) => Ok(path.into()),
        None => Ok(PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?).join(default)),
    }
}

pub fn upgrade() -> Result {
    let Ok(target) = env::var("AC_INSTALL_REVISION") else {
        return run("./install.sh", &[]);
    };
    let store = location("AC_STORE", ".local/share/agent-company")?;
    let mut step = "upgrade checks";
    staged(&store, &target, &mut step).inspect_err(|error| {
        if !RECORDED.load(Ordering::Relaxed) {
            diagnostic(&store, step, None, &error.to_string());
        }
    })
}

fn staged(store: &Path, target: &str, step: &mut &str) -> Result {
    let pending = store.join("runtime/upgrade-pending");
    let marker = fs::read_to_string(&pending)?;
    let (_, revision) = marker
        .trim_end()
        .split_once(' ')
        .ok_or("Missing upgrade revision")?;
    if target != revision
        || env::var_os("AC_UPGRADE_REVISION").is_some_and(|r| !r.is_empty() && r != revision)
    {
        return Err("Requested upgrade revision differs from checkout".into());
    }
    clean(revision)?;
    if [".tools", ".tools/bin", ".tools/lib"]
        .iter()
        .any(|path| Path::new(path).is_symlink())
    {
        return Err("Upgrade needs a private .tools directory".into());
    }
    *step = "clear upgrade stage";
    match fs::remove_dir_all(STAGE) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => (),
    }
    fs::create_dir_all(STAGE)?;
    *step = "upgrade install";
    let installed = install(store, revision);
    let cleanup = fs::remove_dir_all(STAGE);
    installed?;
    *step = "upgrade cleanup";
    cleanup?;
    match fs::remove_file(pending) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    println!("Installed {revision}");
    Ok(())
}

pub fn cases() -> Result {
    diagnostic::cases();
    Ok(())
}
