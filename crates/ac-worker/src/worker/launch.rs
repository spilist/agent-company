use super::{Result, opencode::Pair};
use serde_json::Value;
use std::{
    io::Write,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const KEPT: [&str; 11] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TERM",
    "COLORTERM",
    "TERM_PROGRAM",
    "LANG",
    "TMUX",
    "TMUX_PANE",
];

pub(super) fn kept(start: &ac_agents::Start, name: &str) -> bool {
    KEPT.contains(&name) || name.starts_with("LC_") || start.env.contains(&name)
}

pub(super) fn git_identity(command: &mut std::process::Command, record: &Value) {
    if record["repository"] == "ac" {
        ac_agents::worker_identity(command);
    }
}

pub(super) fn pi_concurrency() -> Result<Option<String>> {
    std::env::var_os("AC_WORKER_CONCURRENCY_PI")
        .map(|value| {
            let value = value
                .into_string()
                .map_err(|_| "AC_WORKER_CONCURRENCY_PI must be UTF-8")?;
            validate_pi_concurrency(&value)
        })
        .transpose()
}

pub(super) fn recorded_pi_concurrency(record: &Value) -> Result<Option<String>> {
    let Some(value) = record.get("pi_concurrency") else {
        return Ok(None);
    };
    value
        .as_str()
        .ok_or_else(|| "recorded AC_WORKER_CONCURRENCY_PI is not a string".into())
        .and_then(validate_pi_concurrency)
        .map(Some)
}

fn validate_pi_concurrency(value: &str) -> Result<String> {
    let limit: u16 = value
        .parse()
        .map_err(|_| "AC_WORKER_CONCURRENCY_PI must be a whole number from 1 to 1024")?;
    if !(1..=1024).contains(&limit) {
        return Err("AC_WORKER_CONCURRENCY_PI must be a whole number from 1 to 1024".into());
    }
    Ok(value.into())
}

pub(super) fn configure_pi_environment(
    command: &mut std::process::Command,
    limit: Option<&str>,
    root: &Path,
    overlord_socket: Option<&std::ffi::OsStr>,
    model: &str,
) {
    command.env("AC_WORKER_PI", "1");
    command.env("AC_PI_MODEL", model);
    command.env("PI_HARDWARE_CURSOR", "1");
    command.env(
        "NODE_OPTIONS",
        format!(
            "--import={:?}",
            root.join("extensions/ac-credential.mjs").to_string_lossy()
        ),
    );
    if let Some(limit) = limit {
        command.env("AC_WORKER_CONCURRENCY_PI", limit);
    }
    if let Some(socket) = overlord_socket.filter(|socket| Path::new(socket).is_absolute()) {
        command.env("OVERLORD_SOCK", socket);
    }
}

pub(super) fn ensure_pi_hardware_cursor(root: &Path, cwd: &Path) -> Result<()> {
    for path in [root.join("settings.json"), cwd.join(".pi/settings.json")] {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        let settings: Value = serde_json::from_slice(&bytes)?;
        if settings.get("showHardwareCursor") == Some(&Value::Bool(false)) {
            return Err(format!(
                "Pi setting showHardwareCursor=false in {} disables guarded worker input",
                path.display()
            )
            .into());
        }
    }
    Ok(())
}

pub(super) struct PiCredential {
    _room: tempfile::TempDir,
    path: PathBuf,
    served: Arc<AtomicBool>,
    server: Option<std::thread::JoinHandle<()>>,
}

impl Drop for PiCredential {
    fn drop(&mut self) {
        if !self.served.load(Ordering::Acquire) {
            let _ = UnixStream::connect(&self.path);
        }
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

pub(super) fn configure_pi_credential(
    command: &mut std::process::Command,
    key: &str,
) -> Result<PiCredential> {
    let room = tempfile::Builder::new()
        .prefix("ac-pi-credential-")
        .tempdir()?;
    std::fs::set_permissions(room.path(), std::fs::Permissions::from_mode(0o700))?;
    let path = room.path().join("handoff");
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;
    let served = Arc::new(AtomicBool::new(false));
    let thread_served = served.clone();
    let secret = key.to_owned();
    let server = std::thread::Builder::new()
        .name("ac-pi-credential".into())
        .spawn(move || {
            loop {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.write_all(secret.as_bytes());
                        let _ = stream.shutdown(std::net::Shutdown::Write);
                        thread_served.store(true, Ordering::Release);
                        break;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        })?;
    command.env("AC_PI_CREDENTIAL_SOCKET", &path);
    Ok(PiCredential {
        _room: room,
        path,
        served,
        server: Some(server),
    })
}

pub(super) fn begin(
    record: &Value,
    tree: &Path,
    files: &Path,
) -> Result<(ac_agents::Start, Option<Pair>)> {
    let worker = ac_agents::worker::worker(record["agent"].as_str().unwrap_or_default())
        .ok_or("AGENT is not a known agent")?;
    let model = record["model"].as_str();
    let profile = record["account_binding"]["route"]["profile"].as_str();
    let prompt = files.join("prompt.txt");
    if worker.name == "opencode" && !record["account_binding"].is_null() {
        // An automatic start opens only the recorded pair, whatever the global configuration says.
        let pair = Pair::parse(
            model.unwrap_or_default(),
            record["go_model"].as_str().unwrap_or_default(),
        )
        .map_err(|e| format!("This automatic OpenCode start has no valid model pair: {e}"))?;
        // The v2 interactive command has no --model; the configuration names it.
        let argument =
            (record["account_binding"]["opencode_db"] != true).then_some(pair.free.as_str());
        return Ok((worker.start(tree, &prompt, argument, profile), Some(pair)));
    }
    Ok((worker.start(tree, &prompt, model, profile), None))
}

pub(super) fn sign_in(
    binding: &ac_agents::account::Binding,
    secret: Option<(String, String)>,
    (model, limit): (Option<&str>, impl FnOnce() -> Result<Option<String>>),
    argv: &mut Vec<std::ffi::OsString>,
    command: &mut std::process::Command,
) -> Result<Option<PiCredential>> {
    binding.apply(command);
    if binding.agent() != "pi" {
        command.envs(secret);
        return Ok(None);
    }
    let root = binding.pi_root()?;
    super::pi_setup::add_session_dir(argv, &root);
    super::pi_setup::add_extensions(argv, &root);
    let overlord_socket = std::env::var_os("OVERLORD_SOCK");
    let model = model.ok_or("Pi needs a model in Settings")?;
    configure_pi_environment(
        command,
        limit()?.as_deref(),
        &root,
        overlord_socket.as_deref(),
        model,
    );
    let (variable, value) = secret.ok_or("Pi start requires its verified provider key")?;
    if variable != "OPENGATEWAY_API_KEY" {
        return Err(format!("Pi start requires OPENGATEWAY_API_KEY, not {variable}").into());
    }
    Ok(Some(configure_pi_credential(command, &value)?))
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
