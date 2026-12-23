use super::Result;
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    fs,
    io::{ErrorKind, IsTerminal},
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        process::ExitStatusExt,
    },
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    signal::unix::{SignalKind, signal},
    time::{Instant, sleep},
};

pub const HELP: &str = "usage: ac workspace copy STORE -- COMMAND [ARGUMENT...]

Run COMMAND on a private copy of STORE and remove the copy when COMMAND ends.
COMMAND reads the copy's path from AC_STORE_COPY:

  ac workspace copy STORE -- sh -c 'du -h \"$AC_STORE_COPY\"/*'

The copy holds consistent backups of journal.sqlite3 and conversations.sqlite3 and
nothing else, so it carries no key, session credential, push device or worker setting.
Conversation text is copied as written. A server started on the copy creates its own
keys; give it a private HOME and XDG_RUNTIME_DIR, or it changes the live reply routes.
INT, TERM, HUP and QUIT are passed on to COMMAND, which is killed when it still runs
5 seconds later. Processes it leaves in its process group are stopped before the copy
is removed. It cannot read from a terminal. STORE cannot be inside the copies' folder.
Copies live in ~/.cache/agent-company/store-copies. If this command is killed, the
next `copy` or `look STORE` removes what it left.
Exit status: COMMAND's own, 128 plus the signal that ended it, or 2 when the copy
could not be made or removed.";

const DATABASES: [&str; 2] = ["journal.sqlite3", "conversations.sqlite3"];
const PREFIX: &str = "ac-store-copy-";
const GRACE: Duration = Duration::from_secs(5);

pub(super) struct Scratch {
    directory: tempfile::TempDir,
    _owner: fs::File,
}

impl Scratch {
    pub(super) fn claim(store: &Path) -> Result<Self> {
        let home = std::env::var_os("HOME").ok_or("Set HOME")?;
        let parent = PathBuf::from(home).join(".cache/agent-company/store-copies");
        crate::storage::create_directory(&parent)?;
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700))?;
        if store.canonicalize()?.starts_with(parent.canonicalize()?) {
            return Err(format!(
                "The store {} is inside the folder for copies {}; nothing is copied",
                store.display(),
                parent.display()
            )
            .into());
        }
        let claims = fs::File::open(&parent)?;
        claims.lock()?;
        for entry in fs::read_dir(&parent)? {
            let entry = entry?;
            if !entry.file_name().to_string_lossy().starts_with(PREFIX)
                || !entry.file_type()?.is_dir()
            {
                continue;
            }
            let path = entry.path();
            match remove_unowned(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    return Err(format!("Cannot remove {}: {error}", path.display()).into());
                }
                _ => (),
            }
        }
        let directory = tempfile::Builder::new()
            .prefix(PREFIX)
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(&parent)?;
        let owner = fs::File::open(directory.path())?;
        owner.lock()?;
        Ok(Self {
            directory,
            _owner: owner,
        })
    }

    pub(super) fn path(&self) -> &Path {
        self.directory.path()
    }

    pub(super) fn remove(self) -> Result<()> {
        let path = self.path();
        remove_tree(path)
            .map_err(|error| format!("Cannot remove {}: {error}", path.display()).into())
    }
}

fn remove_unowned(path: &Path) -> std::io::Result<()> {
    if fs::File::open(path)?.try_lock().is_ok() {
        remove_tree(path)?;
    }
    Ok(())
}

fn remove_tree(path: &Path) -> std::io::Result<()> {
    let _ = restore_access(path);
    fs::remove_dir_all(path)
}

fn restore_access(directory: &Path) -> std::io::Result<()> {
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            restore_access(&entry.path())?;
        }
    }
    Ok(())
}

pub(super) fn copy_store(from: &Path, to: &Path) -> Result<()> {
    crate::storage::create_directory(to)?;
    for name in DATABASES {
        let source = from.join(name);
        if name != DATABASES[0] && !source.try_exists()? {
            continue;
        }
        let source = crate::storage::read_database(&source)?;
        let snapshot = source.unchecked_transaction()?;
        snapshot.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
        let copy = to.join(name);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&copy)?;
        snapshot.backup(
            rusqlite::MAIN_DB,
            copy,
            None::<fn(rusqlite::backup::Progress)>,
        )?;
        snapshot.commit()?;
    }
    Ok(())
}

pub(super) fn run(store: &str, program: &str, args: &[&str]) -> Result<i32> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(copied(Path::new(store), program, args))
}

async fn copied(store: &Path, program: &str, args: &[&str]) -> Result<i32> {
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let mut quit = signal(SignalKind::quit())?;
    let scratch = Scratch::claim(store)?;
    let copy = scratch.path().join("store");
    copy_store(store, &copy)?;
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .env("AC_STORE_COPY", &copy)
        .process_group(0);
    if std::io::stdin().is_terminal() {
        command.stdin(Stdio::null());
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Cannot start {program}: {error}"))?;
    let group = child
        .id()
        .and_then(|id| Pid::from_raw(id as i32))
        .ok_or("The command has no process group")?;
    let mut stopping = false;
    let mut force = std::pin::pin!(sleep(GRACE));
    let status = loop {
        let passed = tokio::select! {
            status = child.wait() => break status?,
            _ = interrupt.recv() => Signal::INT,
            _ = terminate.recv() => Signal::TERM,
            _ = hangup.recv() => Signal::HUP,
            _ = quit.recv() => Signal::QUIT,
            () = &mut force, if stopping => {
                let _ = kill_process_group(group, Signal::KILL);
                break child.wait().await?;
            }
        };
        if !stopping {
            stopping = true;
            force.as_mut().reset(Instant::now() + GRACE);
        }
        let _ = kill_process_group(group, passed);
    };
    let until = Instant::now() + Duration::from_secs(2);
    while kill_process_group(group, Signal::KILL).is_ok() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    scratch.remove()?;
    Ok(status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)))
}
