pub(in crate::workspace) mod png;
pub(crate) mod rules;
use super::Result;
use std::{
    fmt, fs,
    net::TcpListener,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug)]
pub(super) enum CaptureFailure {
    Unavailable(String),
    Invalid(String),
    ServerExit(String),
    ServerUnavailable(String),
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
            Self::Unavailable(error)
            | Self::Invalid(error)
            | Self::ServerExit(error)
            | Self::ServerUnavailable(error) => f.write_str(error),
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
    crate::storage::create_directory(&dir)?;
    Ok(dir)
}

fn free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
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
    crate::storage::create_directory(&out)?;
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
    let server_error = super::landing::BoundedTail::default();
    command.stderr(Stdio::piped());
    if let Some(fixture) = &fixture {
        command.env("AC_REPOSITORIES", fixture.repositories);
    } else if let Some(file) = super::repositories::host_file() {
        command.env("AC_REPOSITORIES", file);
    }
    command.process_group(0);
    let mut child = command
        .spawn()
        .map_err(|e| CaptureFailure::ServerUnavailable(e.to_string()))?;
    server_error.drain(child.stderr.take().expect("stderr is piped above"));
    if let Err(mut error) = server::wait_listening(&mut child) {
        stop_child(&mut child);
        let note = server_error.text();
        if !note.is_empty()
            && let CaptureFailure::ServerExit(detail) | CaptureFailure::ServerUnavailable(detail) =
                &mut error
        {
            detail.push_str(&format!("; server stderr: {note}"));
        }
        return Err(error);
    }
    let mut validating = false;
    let outcome = (|| -> Result<()> {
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
        if let Err(error) = super::landing::bounded_diagnostic_for(
            "Screen browser",
            driver,
            &[],
            Duration::from_secs(300),
            Some(&token),
        ) {
            super::landing::stop_owned_group(&browser_owner);
            let mut message = error.to_string();
            if observation.is_file() {
                validating = true;
                let observed = fs::read_to_string(&observation).unwrap_or_default();
                message.push_str(&format!(
                    "; observed: {}",
                    safe_observation(&observed, &token)
                ));
                return Err(message.into());
            }
            if !complete.is_file() && !measurements.is_file() {
                return Err(message.into());
            }
        }
        validating = complete.is_file() || measurements.is_file();
        if !measurements.is_file() {
            return Err(format!(
                "{} exited without measurements. Update that checkout to a revision with the capture script, and run the Node version its package.json names",
                web.join("playwright.config.ts").display()
            )
            .into());
        }
        let failed = rules::report(&origin, out, &measurements, landing)?;
        if !automatic {
            for line in failed {
                println!("{line}");
            }
            if fixture.is_none() {
                println!("Captured into {}", out.display());
            }
        }
        Ok(())
    })();
    let exit = match outcome {
        Err(_) if !validating => server::exited(&mut child),
        _ => None,
    };
    stop_child(&mut child);
    match outcome {
        Ok(()) => Ok(()),
        Err(error) if validating => Err(CaptureFailure::invalid(error)),
        Err(error) => Err(match exit {
            Some(status) => CaptureFailure::ServerExit(format!(
                "The disposable server exited: {status}; {error}; server stderr: {}",
                server_error.text()
            )),
            None => CaptureFailure::unavailable(error),
        }),
    }
}

mod server;
pub(super) use server::serve;
