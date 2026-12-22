//! Dependency preparation before ac and its formal tools have been built.
use std::{
    env, fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{Result, git, together, web::npm};
use std::io::Write;
mod diagnostic {
    use std::io::{Read, Write};
    pub(crate) fn collect_diagnostic(
        mut stream: impl Read,
        mut output: impl Write,
    ) -> (String, bool) {
        let mut buffer = [0u8; 4096];
        let mut line = Vec::new();
        let mut selected = String::new();
        let mut last = String::new();
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 {
                break;
            }
            let _ = output.write_all(&buffer[..n]);
            for byte in &buffer[..n] {
                if *byte == b'\n' {
                    let text = String::from_utf8_lossy(&line).trim().to_owned();
                    if !text.is_empty() {
                        let lower = text.to_ascii_lowercase();
                        if selected.is_empty()
                            && ["error", "err!", "failed", "fatal", "enoent"]
                                .iter()
                                .any(|word| lower.contains(word))
                        {
                            selected = text.clone();
                        }
                        last = text;
                    }
                    line.clear();
                } else if line.len() < 2048 {
                    line.push(*byte);
                }
            }
        }
        if !line.is_empty() {
            let text = String::from_utf8_lossy(&line).trim().to_owned();
            let lower = text.to_ascii_lowercase();
            if selected.is_empty()
                && ["error", "err!", "failed", "fatal", "enoent"]
                    .iter()
                    .any(|word| lower.contains(word))
            {
                selected = text.clone();
            }
            if !text.is_empty() {
                last = text;
            }
        }
        if selected.is_empty() {
            (last, false)
        } else {
            (selected, true)
        }
    }

    #[cfg(test)]
    mod diagnostic_tests {
        use super::*;
        use std::io::{self, Cursor};

        #[test]
        fn error_survives_warnings_and_later_parallel_output() {
            let stderr = format!(
                "{}npm ERR! network ECONNRESET\n",
                "warning-warning-warning\n".repeat(100)
            );
            let stdout = "ok1\nok2\nok3\nok4\n";
            assert_eq!(
                collect_diagnostic(Cursor::new(stderr), io::sink()),
                ("npm ERR! network ECONNRESET".into(), true)
            );
            assert!(!collect_diagnostic(Cursor::new(stdout), io::sink()).1);
        }
    }
}
use diagnostic::collect_diagnostic;
use std::process::{Command, Stdio};

fn run(program: &str, args: &[&str]) -> Result {
    crate::run(crate::command(program).args(args))
}

fn closed_failure_kind(detail: &str) -> &'static str {
    let text = detail.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
    if has(&["no such file or directory", "os error 2)", "enoent"]) {
        "missing"
    } else if has(&["permission denied", "os error 13)", "eacces"]) {
        "denied"
    } else if has(&["no space left", "os error 28)", "enospc"]) {
        "space"
    } else if has(&["cannot allocate memory", "out of memory", "os error 12)"]) {
        "memory"
    } else if has(&[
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
    let err_reader = std::thread::spawn(move || collect_diagnostic(stderr, io::stderr()));
    let out_reader = std::thread::spawn(move || collect_diagnostic(stdout, io::stdout()));
    let status = child.wait()?;
    let err = err_reader.join().map_err(|_| "stderr reader failed")?;
    let out = out_reader.join().map_err(|_| "stdout reader failed")?;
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
    diagnosed(crate::command(program).args(args), step, store)
}

fn install_npm(store: &Path, args: &[&str]) -> Result {
    let npm = crate::web::pinned_npm().inspect_err(|error| {
        diagnostic(store, "resolve npm", None, &error.to_string());
    })?;
    diagnosed(
        crate::command(npm).args(["--prefix", WEB]).args(args),
        &format!("npm {}", args.join(" ")),
        store,
    )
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

const WEB_INPUTS: [(&str, &str); 2] = [
    ("package-lock.json", ".ac-lock"),
    ("package.json", ".ac-manifest"),
];

fn web_inputs() -> io::Result<Vec<(&'static str, Vec<u8>)>> {
    WEB_INPUTS
        .into_iter()
        .map(|(input, receipt)| Ok((receipt, fs::read(Path::new("web").join(input))?)))
        .collect()
}

pub fn web() -> Result {
    let inputs = web_inputs()?;
    npm("web", &["ci", "--ignore-scripts"])?;
    if web_inputs()? != inputs {
        return Err("Web package inputs changed during installation; rerun web-bootstrap".into());
    }
    for (receipt, bytes) in inputs {
        fs::write(Path::new("web/node_modules").join(receipt), bytes)?;
    }
    Ok(())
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

pub fn share() -> Result {
    if Path::new("web").is_symlink() {
        return Err("Use this checkout’s own web directory.".into());
    }
    let primary = primary()?.join("web");
    if primary.canonicalize()? == Path::new("web").canonicalize()? {
        return Err("This is the main checkout. Run cargo xtask web-bootstrap.".into());
    }
    let local = Path::new("web/node_modules");
    if local.is_symlink() {
        fs::remove_file(local)?;
    }
    let installed = primary.join("node_modules");
    let inputs = web_inputs()?;
    let matches = |dir: &Path| {
        inputs.iter().all(|(receipt, expected)| {
            fs::read(dir.join(receipt)).is_ok_and(|bytes| bytes == *expected)
        })
    };
    let bin = local.join(".bin");
    if bin.is_dir() && !bin.is_symlink() {
        return if matches(local) { Ok(()) } else { web() };
    }
    if !installed.join(".bin").is_dir() || !matches(&installed) {
        return web();
    }
    fs::create_dir_all(local)?;
    for entry in fs::read_dir(installed)? {
        let entry = entry?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if (text.starts_with('.') && text != ".bin") || matches!(&*text, "$app" | "node_modules") {
            continue;
        }
        let link = local.join(name);
        if link.is_symlink() {
            fs::remove_file(&link)?;
        }
        symlink(entry.path(), link)?;
    }
    Ok(())
}

fn clean(revision: &str) -> Result {
    if git(&["rev-parse", "HEAD"])? != revision || !git(&["status", "--porcelain"])?.is_empty() {
        return Err("Upgrade needs a clean checkout at the requested revision".into());
    }
    Ok(())
}

const STAGE: &str = ".tools/upgrade-stage";
const WEB: &str = ".tools/upgrade-stage/web";

fn install(store: &Path, revision: &str) -> Result {
    install_run(
        store,
        "git archive",
        "git",
        &[
            "archive",
            "--output=.tools/upgrade-stage/source.tar",
            revision,
            "web",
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
        || install_npm(store, &["ci", "--ignore-scripts"]),
        || {
            diagnosed(
                crate::command("cargo").args(["xtask", "formal"]),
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
                crate::command("cargo").args(["build", "--release", "--locked", "-p", "ac-cli"]),
                "cargo build",
                store,
            )
        },
        || install_npm(store, &["run", "workspace"]),
    )?;
    clean(revision)?;
    let settings = location("AC_SETTINGS", ".config/agent-company/workspace.env")?;
    install_run(
        store,
        "workspace upgrade",
        "target/release/ac",
        &[
            "workspace",
            "upgrade",
            store.to_str().ok_or("Invalid store path")?,
            settings.to_str().ok_or("Invalid settings path")?,
            ".tools/upgrade-stage/web/dist/workspace",
            revision,
        ],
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
    fs::remove_file(pending)?;
    println!("Installed {revision}");
    Ok(())
}
