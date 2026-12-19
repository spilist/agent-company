//! `ac workspace look`: photograph the installed build so main sees the screens
//! before the commander does.
//!
//! The production store is copied read-only to a disposable directory outside the
//! store, the installed build (`STORE/runtime/current`) serves the copy on a free
//! loopback port, and `web/playwright.config.ts` captures six screens at phone and desktop
//! widths plus the machine-checkable product rules. SQLite may update reader marks in the
//! shared WAL index. Stored data and the running service are left alone.

pub(in crate::workspace) mod png;
pub(in crate::workspace) mod rules;
use super::Result;
use std::{
    fmt, fs,
    io::Read,
    net::TcpListener,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Debug)]
pub(super) enum CaptureFailure {
    Unavailable(String),
    Invalid(String),
}

impl CaptureFailure {
    pub(super) fn unavailable(error: impl fmt::Display) -> Self {
        Self::Unavailable(error.to_string())
    }

    fn invalid(error: impl fmt::Display) -> Self {
        Self::Invalid(error.to_string())
    }
}

impl fmt::Display for CaptureFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(error) | Self::Invalid(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for CaptureFailure {}

fn normalized(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn safe_observation(text: &str, token: &str) -> String {
    let redacted = text.replace(token, "[redacted]");
    let characters = redacted.chars().collect::<Vec<_>>();
    let start = characters.len().saturating_sub(4096);
    normalized(characters[start..].iter().collect::<String>().as_bytes())
}

pub const HELP: &str = "usage: ac workspace look STORE [OUTDIR]

Serve a read-only copy of STORE with the installed build (STORE/runtime/current)
on a free loopback port, capture level 0, repository zoom, goal whiteboard, a
post-it, the file explorer and the company links index at 390x844 touch and
1280x800 (12 photographs), and evaluate the machine-checkable product rules
(no duplicate information, squares only, numbers carry sources, no horizontal
scroll, no shortcut to what is already on screen) per screen. A failed rule fails the automatic
installation comparison and prints on a manual look.
Photographs and the rule list go to OUTDIR (default ./look-<date>).

The copy lives in a temporary directory outside STORE and is removed when the
command ends. Stored data is preserved and the service stays running.
SQLite may update reader marks in journal.sqlite3-shm.
The capture script is web/playwright.config.ts of the ac checkout
run from, or the directory named by AC_LOOK_WEB_DIR; run `cargo xtask web-bootstrap`
there first, or the command says so and stops without touching anything.";

const UNCOPIED: [&str; 9] = [
    "journal.sqlite3",
    "journal.sqlite3-wal",
    "journal.sqlite3-shm",
    "journal.sqlite3-journal",
    "runtime",
    "backups",
    "evidence",
    "sources",
    "journal-requests",
];

pub fn copy_store(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    let journal = crate::storage::read_database(&from.join("journal.sqlite3"))?;
    let snapshot = journal.unchecked_transaction()?;
    snapshot.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
    snapshot.backup(
        rusqlite::MAIN_DB,
        to.join("journal.sqlite3"),
        None::<fn(rusqlite::backup::Progress)>,
    )?;
    snapshot.commit()?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if UNCOPIED.contains(&name.to_string_lossy().as_ref()) {
            continue;
        }
        super::upgrade::copy(&entry.path(), &to.join(name))?;
    }
    Ok(())
}

fn scratch() -> Result<PathBuf> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate a temporary store name")?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!(
        "ac-look-{}-{stamp}-{}",
        std::process::id(),
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ));
    fs::create_dir(&dir)?;
    Ok(dir)
}

fn free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

fn scan_listening<R: Read>(mut reader: R, ready: impl FnOnce()) -> bool {
    const MAX_LINE: usize = 4096;
    const READY: &[u8] = b"Workspace listening on ";
    let mut line = Vec::with_capacity(128);
    let mut overlong = false;
    let mut buffer = [0; 4096];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) | Err(_) => return false,
            Ok(count) => count,
        };
        for byte in &buffer[..count] {
            if *byte == b'\n' {
                if !overlong && line.starts_with(READY) {
                    ready();
                    let _ = std::io::copy(&mut reader, &mut std::io::sink());
                    return true;
                }
                line.clear();
                overlong = false;
            } else if !overlong && line.len() < MAX_LINE {
                line.push(*byte);
            } else {
                line.clear();
                overlong = true;
            }
        }
    }
}

fn wait_listening(stdout: std::process::ChildStdout) -> Result<()> {
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        scan_listening(stdout, || {
            let _ = send.send(());
        });
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    match recv.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        Ok(()) => Ok(()),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err("The disposable server closed its output before readiness".into())
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err("The disposable server did not start listening within 15 seconds".into())
        }
    }
}

fn web_dir(checkout: Option<&Path>) -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("AC_LOOK_WEB_DIR") {
        let dir = PathBuf::from(dir);
        if dir.join("playwright.config.ts").is_file() {
            return Ok(dir);
        }
        return Err(format!(
            "AC_LOOK_WEB_DIR {} holds no playwright.config.ts",
            dir.display()
        )
        .into());
    }
    let mut dir = checkout
        .map(Path::to_owned)
        .map_or_else(std::env::current_dir, Ok)?;
    loop {
        let web = dir.join("web");
        if web.join("playwright.config.ts").is_file() && web.join("package.json").is_file() {
            return Ok(web);
        }
        match dir.parent().filter(|_| checkout.is_none()) {
            Some(parent) => dir = parent.to_path_buf(),
            None => {
                return Err(
                    "Run `ac workspace look` from the ac checkout (cargo xtask web-bootstrap there first), or set AC_LOOK_WEB_DIR to its web directory"
                        .into(),
                );
            }
        }
    }
}

use super::landing::{key_text, stop_child};

pub(crate) fn node_command() -> Command {
    Command::new("node")
}

pub fn run(args: &[&str]) -> Result<()> {
    match args {
        [store, out @ ..] if out.len() <= 1 => look(store, out.first().copied()),
        _ => Err(HELP.into()),
    }
}

fn look(store: &str, out: Option<&str>) -> Result<()> {
    let store = Path::new(store);
    if !store.is_dir() {
        return Err(format!("{} is not a workspace store directory", store.display()).into());
    }
    let current = store.join("runtime/current");
    let missing = || {
        format!(
            "No installed build at {}; install the build first (./install.sh)",
            current.display()
        )
    };
    let runtime = current.canonicalize().map_err(|_| missing())?;
    let ac = runtime.join("ac");
    let assets = runtime.join("workspace");
    if !ac.is_file() || !assets.join("index.html").is_file() {
        return Err(missing().into());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let out = match out {
        Some(out) => PathBuf::from(out),
        None => PathBuf::from(format!("look-{stamp}")),
    };
    let store = store.canonicalize()?;
    let absolute = if out.is_absolute() {
        out.clone()
    } else {
        std::env::current_dir()?.join(&out)
    };
    let ancestor = absolute
        .ancestors()
        .find(|path| path.exists())
        .ok_or("Capture folder has no existing ancestor")?
        .canonicalize()?;
    if ancestor.starts_with(&store) {
        return Err(format!(
            "The capture folder {} is inside the store {}; nothing is captured",
            out.display(),
            store.display()
        )
        .into());
    }
    fs::create_dir_all(&out)?;
    let out = out.canonicalize()?;
    let scratch = scratch()?;
    let result = serve_and_capture(&store, &ac, &assets, &out, &scratch, None);
    let _ = fs::remove_dir_all(&scratch);
    result
}

#[derive(Clone, Copy)]
pub(super) struct Fixture<'a> {
    pub repositories: &'a Path,
    pub checkout: &'a Path,
    pub automatic: bool,
    pub enforce: bool,
}

pub(super) fn serve_and_capture(
    store: &Path,
    ac: &Path,
    assets: &Path,
    out: &Path,
    scratch: &Path,
    fixture: Option<Fixture<'_>>,
) -> Result<()> {
    serve_and_capture_evidence(store, ac, assets, out, scratch, fixture)
        .map_err(|error| Box::new(error) as Box<dyn std::error::Error>)
}

pub(super) fn serve_and_capture_evidence(
    store: &Path,
    ac: &Path,
    assets: &Path,
    out: &Path,
    scratch: &Path,
    fixture: Option<Fixture<'_>>,
) -> std::result::Result<(), CaptureFailure> {
    let copy = scratch.join("store");
    copy_store(store, &copy).map_err(CaptureFailure::unavailable)?;
    let port = free_port().map_err(CaptureFailure::unavailable)?;
    let address = format!("127.0.0.1:{port}");
    let origin = format!("http://127.0.0.1:{port}");
    let this = std::env::current_exe().map_err(CaptureFailure::unavailable)?;
    let direct = ac.canonicalize().map_err(CaptureFailure::unavailable)? == this;
    // An upgrade can replace the caller's PATH entry while we copy the store.
    // Reopen the running image even after its old name has been unlinked.
    let mut command = Command::new(if cfg!(target_os = "linux") {
        Path::new("/proc/self/exe")
    } else {
        &this
    });
    command.arg("workspace");
    if direct {
        command.arg("serve");
    } else {
        command
            .arg("look-serve")
            .arg(std::process::id().to_string())
            .arg(ac);
    }
    command
        .arg(&copy)
        .arg(assets)
        .arg(&address)
        .arg(&origin)
        .stdin(Stdio::piped())
        .env_clear()
        .env("HOME", scratch)
        .env("XDG_RUNTIME_DIR", scratch)
        .stdout(Stdio::piped());
    if direct {
        command.arg("--exit-on-stdin-close");
    }
    let automatic = fixture.as_ref().is_some_and(|f| f.automatic);
    let landing = fixture.is_some();
    let enforce = fixture.as_ref().is_some_and(|f| f.enforce);
    let server_error = super::landing::BoundedTail::default();
    command.stderr(Stdio::piped());
    if let Some(fixture) = &fixture {
        command.env("AC_REPOSITORIES", fixture.repositories);
    } else if let Some(file) = super::repositories::host_file() {
        command.env("AC_REPOSITORIES", file);
    }
    // The parent death signal follows this thread, so it must outlive the child.
    command.process_group(0);
    let mut child = command.spawn().map_err(CaptureFailure::unavailable)?;
    let stdout = child.stdout.take().expect("stdout is piped above");
    server_error.drain(child.stderr.take().expect("stderr is piped above"));
    let mut validating = false;
    let outcome = (|| -> Result<()> {
        if let Err(error) = wait_listening(stdout) {
            let note = server_error.text();
            return Err(if note.is_empty() {
                error
            } else {
                format!("{error}; server stderr: {note}").into()
            });
        }
        let token = key_text(ac, &copy)?;
        let web = web_dir(fixture.map(|f| f.checkout))?;
        fs::create_dir_all(out)?;
        let measurements = scratch.join("measurements.json");
        let observation = scratch.join("observation");
        let complete = scratch.join("complete");
        let browser_owner = scratch.join("browser-owner");
        let mut driver = node_command();
        driver
            .arg(web.join("playwright.config.ts"))
            .current_dir(&web)
            .env("AC_LOOK_ORIGIN", &origin)
            .env("AC_LOOK_OUTDIR", out)
            .env("AC_LOOK_TOKEN", &token)
            .env("AC_LOOK_MEASUREMENTS", &measurements)
            .env("AC_LOOK_OBSERVATION", &observation)
            .env("AC_LOOK_COMPLETE", &complete)
            .env("AC_LOOK_BROWSER_OWNER", &browser_owner);
        if let Err(error) =
            super::landing::bounded_diagnostic_for(driver, &[], Duration::from_secs(300))
        {
            super::landing::stop_owned_group(&browser_owner);
            let mut message = format!(
                "Screen browser failed. {}",
                error.to_string().replace(&token, "[redacted]")
            );
            if observation.is_file() {
                validating = true;
                let observed = fs::read_to_string(&observation).unwrap_or_default();
                message.push_str(&format!(
                    "; observed: {}",
                    safe_observation(&observed, &token)
                ));
                return Err(message.into());
            }
            if !complete.is_file() {
                return Err(message.into());
            }
        }
        validating = true;
        if !measurements.is_file() {
            return Err(format!(
                "{} exited without measurements. Update that checkout to a revision with the capture script, and run the Node version its package.json names",
                web.join("playwright.config.ts").display()
            )
            .into());
        }
        let failed = finish_capture(&origin, out, &measurements, landing, enforce)?;
        // The queue's comparison keeps the service output quiet, as the driver's own output is.
        if !automatic {
            for line in failed {
                println!("{line}");
            }
            println!("Captured into {}", out.display());
        }
        Ok(())
    })();
    // On Linux the other build replaces the launcher and has the same PID.
    // Elsewhere wait closes the sole writer so the launcher can reap its child.
    stop_child(&mut child);
    match outcome {
        Ok(()) => Ok(()),
        Err(error) if validating => Err(CaptureFailure::invalid(error)),
        Err(error) => Err(CaptureFailure::unavailable(error)),
    }
}

fn finish_capture(
    origin: &str,
    out: &Path,
    measurements: &Path,
    complete: bool,
    enforce: bool,
) -> Result<Vec<String>> {
    let failed = rules::report(origin, out, measurements, complete)?;
    if enforce && !failed.is_empty() {
        return Err(format!("Screen rules failed: {}", failed.join("; ")).into());
    }
    Ok(failed)
}

#[test]
fn automatic_capture_rejects_a_failed_fixed_rule_and_keeps_the_rule_evidence() {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("measurements.json");
    let reading = |screen: &str, size: &str, overflow: i64| {
        json!({"screen":screen,"size":size,"file":format!("{screen}-{size}.png"),"overflow":overflow,
            "chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]})
    };
    let mut readings = Vec::new();
    for screen in rules::SCREEN_PAGES {
        for (size, _, _) in rules::SCREEN_SIZES {
            readings.push(reading(
                screen,
                size,
                if screen == "level0" { 3 } else { 0 },
            ));
        }
    }
    std::fs::write(&input, json!(readings).to_string()).unwrap();
    let error = finish_capture("http://127.0.0.1:1", dir.path(), &input, true, true)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no-horizontal-overflow"), "{error}");
    assert!(dir.path().join("rules.json").is_file());
    let failed = finish_capture("http://127.0.0.1:1", dir.path(), &input, true, false).unwrap();
    assert_eq!(failed.len(), 1);
    assert!(failed[0].contains("no-horizontal-overflow"));
}
#[cfg(target_os = "linux")]
pub(super) fn serve(parent: &str, ac: &str, args: [&str; 4]) -> Result<()> {
    use rustix::process::{
        Pid, Signal, getppid, parent_process_death_signal, set_parent_process_death_signal,
    };
    use std::os::unix::process::CommandExt;
    let expected = parent.parse::<i32>()?;
    set_parent_process_death_signal(Some(Signal::KILL))?;
    if parent_process_death_signal()? != Some(Signal::KILL)
        || getppid().map(Pid::as_raw_pid) != Some(expected)
    {
        return Err("Cannot confirm the capture owner".into());
    }
    Err(Command::new(ac)
        .args(["workspace", "serve"])
        .args(args)
        .exec()
        .into())
}

#[cfg(not(target_os = "linux"))]
pub(super) fn serve(_parent: &str, ac: &str, args: [&str; 4]) -> Result<()> {
    let mut server = Command::new(ac)
        .args(["workspace", "serve"])
        .args(args)
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()?;
    let read = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
    super::landing::stop_child_now(&mut server);
    read?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::scan_listening;

    #[test]
    fn readiness_discards_overlong_and_high_rate_prior_output() {
        let mut input = vec![b'x'; 1_048_576];
        input.push(b'\n');
        input.extend("noise\n".repeat(100_000).bytes());
        input.extend(b"Workspace listening on 127.0.0.1:1\n");
        input.extend(vec![b'z'; 1_048_576]);
        let mut ready = false;
        assert!(scan_listening(std::io::Cursor::new(input), || ready = true));
        assert!(ready);
    }
}
