//! `ac workspace look`: photograph the installed build so main sees the screens
//! before the commander does.
//!
//! The production store is copied read-only to a disposable directory outside the
//! store, the installed build (`STORE/runtime/current`) serves the copy on a free
//! loopback port, and `web/playwright.config.ts` captures six screens at phone and desktop
//! widths plus the machine-checkable product rules. SQLite may update reader marks in the
//! shared WAL index. Stored data and the running service are left alone.

mod rules;
use super::Result;
use std::{
    fs,
    io::{BufRead, BufReader},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::Receiver,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const HELP: &str = "usage: ac workspace look STORE [OUTDIR]

Serve a read-only copy of STORE with the installed build (STORE/runtime/current)
on a free loopback port, capture level 0, repository zoom, goal whiteboard, a
post-it, the file explorer and the company links index at 390x844 touch and
1280x800 (12 photographs), and evaluate the machine-checkable product rules
(no duplicate information, squares only, numbers carry sources) per screen.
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
    // Pin one snapshot even when a writer commits between backup steps.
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

fn wait_listening(stdout: std::process::ChildStdout) -> Result<Receiver<String>> {
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(line) => {
                    if send.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Ok(line) = recv.recv_timeout(Duration::from_millis(100))
            && line.starts_with("Workspace listening on ")
        {
            return Ok(recv);
        }
    }
    Err("The disposable server did not start listening within 15 seconds".into())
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

fn key_text(ac: &Path, copy: &Path) -> Result<String> {
    let output = Command::new(ac)
        .args(["workspace", "key"])
        .arg(copy)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "The installed build could not read back the disposable store key: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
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
    let runtime = store.join("runtime/current");
    let ac = runtime.join("ac");
    let assets = runtime.join("workspace");
    if !ac.is_file() || !assets.join("index.html").is_file() {
        return Err(format!(
            "No installed build at {}; install the build first (./install.sh)",
            runtime.display()
        )
        .into());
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
    // Resolve the nearest existing ancestor before creating anything. This covers aliases such as
    // /var -> /private/var and symlinked parents even when the capture folder does not exist.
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
    let copy = scratch.join("store");
    copy_store(store, &copy)?;
    let port = free_port()?;
    let address = format!("127.0.0.1:{port}");
    let origin = format!("http://127.0.0.1:{port}");
    let mut command = Command::new(ac);
    command
        .args(["workspace", "serve"])
        .arg(&copy)
        .arg(assets)
        .arg(&address)
        .arg(&origin)
        .env_clear()
        .env("HOME", scratch)
        .env("XDG_RUNTIME_DIR", scratch)
        .stdout(Stdio::piped());
    let automatic = fixture.as_ref().is_some_and(|f| f.automatic);
    if automatic {
        command.stderr(Stdio::null());
    }
    if let Some(fixture) = &fixture {
        command.env("AC_REPOSITORIES", fixture.repositories);
    } else if let Some(file) = super::repositories::host_file() {
        command.env("AC_REPOSITORIES", file);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped above");
    let outcome = (|| -> Result<()> {
        let _lines = wait_listening(stdout)?;
        let token = key_text(ac, &copy)?;
        let web = web_dir(fixture.map(|f| f.checkout))?;
        fs::create_dir_all(out)?;
        let measurements = scratch.join("measurements.json");
        let mut driver = Command::new("node");
        driver
            .arg(web.join("playwright.config.ts"))
            .current_dir(&web)
            .env("AC_LOOK_ORIGIN", &origin)
            .env("AC_LOOK_OUTDIR", out)
            .env("AC_LOOK_TOKEN", &token)
            .env("AC_LOOK_MEASUREMENTS", &measurements);
        if automatic {
            super::landing::bounded_for(driver, &[], Duration::from_secs(300))
                .map_err(|e| format!("Screen browser failed. {e}"))?;
        } else if let status = driver.status()?
            && !status.success()
        {
            return Err(format!(
                "The capture script exited with {status}; the photographs in {} are incomplete",
                out.display()
            )
            .into());
        }
        if !measurements.is_file() {
            return Err(format!(
                "{} exited without measurements. Update that checkout to a revision with the capture script, and run the Node version its package.json names",
                web.join("playwright.config.ts").display()
            )
            .into());
        }
        let failed = rules::report(&origin, out, &measurements)?;
        // The queue's comparison keeps the service output quiet, as the driver's own output is.
        if !automatic {
            for line in failed {
                println!("{line}");
            }
            println!("Captured into {}", out.display());
        }
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    outcome
}
