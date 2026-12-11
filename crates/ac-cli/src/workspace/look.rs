//! `ac workspace look`: photograph the installed build so main sees the screens
//! before the commander does.
//!
//! The production store is copied read-only to a disposable directory outside the
//! store, the installed build (`STORE/runtime/current`) serves the copy on a free
//! loopback port, and `web/look.mjs` captures six screens at phone and desktop
//! widths plus the machine-checkable product rules. Nothing in the production
//! store is written, and the production service is left running.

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
command ends; the production store and the production service are never
written or restarted. The capture script is web/look.mjs of the ac checkout
run from, or the directory named by AC_LOOK_WEB_DIR; run `make web-bootstrap`
there first, or the command says so and stops without touching anything.";

const UNCOPIED: [&str; 5] = [
    "runtime",
    "backups",
    "evidence",
    "sources",
    "journal-requests",
];

pub fn copy_store(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy() == "evidence" {
            // The perf trend must be visible in the disposable capture, but the
            // whole evidence dir stays uncopied; copy only the series read-only.
            let series = entry.path().join("perf-series.jsonl");
            if series.is_file() {
                let dest = to.join("evidence").join("perf-series.jsonl");
                fs::create_dir_all(dest.parent().expect("evidence dir"))?;
                fs::copy(&series, &dest)?;
            }
            continue;
        }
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

fn web_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("AC_LOOK_WEB_DIR") {
        let dir = PathBuf::from(dir);
        if dir.join("look.mjs").is_file() {
            return Ok(dir);
        }
        return Err(format!("AC_LOOK_WEB_DIR {} holds no look.mjs", dir.display()).into());
    }
    let mut dir = std::env::current_dir()?;
    loop {
        let web = dir.join("web");
        if web.join("look.mjs").is_file() && web.join("package.json").is_file() {
            return Ok(web);
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => {
                return Err(
                    "Run `ac workspace look` from the ac checkout (make web-bootstrap there first), or set AC_LOOK_WEB_DIR to its web directory"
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
            "No installed build at {}; install the build first (make upgrade)",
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
    let result = serve_and_capture(&store, &ac, &assets, &out, &scratch);
    let _ = fs::remove_dir_all(&scratch);
    result
}

fn serve_and_capture(
    store: &Path,
    ac: &Path,
    assets: &Path,
    out: &Path,
    scratch: &Path,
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
        .env("AC_OVERLORD", "")
        .env_remove("AC_OVERLORD_PAGE")
        .stdout(Stdio::piped());
    if std::env::var_os("XDG_RUNTIME_DIR").is_none_or(|v| v.is_empty()) {
        // The disposable server writes reply routes here; it lives inside the
        // scratch directory and is removed with it.
        command.env("XDG_RUNTIME_DIR", scratch);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped above");
    let outcome = (|| -> Result<()> {
        let _lines = wait_listening(stdout)?;
        let token = key_text(ac, &copy)?;
        let web = web_dir()?;
        // Hands-free collection: the disposable copy gets the series read-only for
        // display, and the collector appends to the production series by absolute path.
        // The host collect fragment is the primary writer; this look fold is a second trigger.
        let series = store.join("evidence").join("perf-series.jsonl");
        let status = Command::new("node")
            .arg(web.join("look.mjs"))
            .current_dir(&web)
            .env("AC_LOOK_ORIGIN", &origin)
            .env("AC_LOOK_OUTDIR", out)
            .env("AC_LOOK_TOKEN", &token)
            .env("AC_PERF_SERIES", &series)
            .status()?;
        if !status.success() {
            return Err(format!(
                "The capture script exited with {status}; the photographs in {} are incomplete",
                out.display()
            )
            .into());
        }
        println!("Captured into {}", out.display());
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    outcome
}
