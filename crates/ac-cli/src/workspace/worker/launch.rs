#[cfg(test)]
pub(super) use super::launch_model::named_model;
pub(super) use super::launch_model::{direct_model, named_model_value};
use super::{Result, overlord, rotation, rotation_generated};
use serde_json::{Value, json};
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

pub(super) const KEPT: [&str; 11] = [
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
) {
    command.env("AC_WORKER_PI", "1");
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

/// The paid Go model of the installation's OpenCode pair.
const GO_MODEL: &str = "AC_WORKER_MODEL_OPENCODE";
/// The free model of the same pair, tried first.
const FREE_MODEL: &str = "AC_WORKER_FREE_MODEL_OPENCODE";
pub(super) const PI_MODEL: &str = "deepseek/deepseek-v4.1-flash-eco";

fn setting(key: &str) -> Result<Option<String>> {
    std::env::var_os(key)
        .map(|s| s.into_string().map_err(|_| format!("{key} must be UTF-8")))
        .transpose()
        .map_err(Into::into)
}

pub(super) fn plain(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && !value.starts_with('-')
        && !value.chars().any(char::is_control)
        && value.len() <= 256
}

/// The model a start passes to the CLI: the explicit `AGENT:MODEL`, else the
/// installation's `AC_WORKER_MODEL_AGENT`, else the CLI's own default.
pub(super) fn model(
    worker: &ac_agents::worker::Worker,
    explicit: Option<&str>,
) -> Result<Option<String>> {
    let key = format!("AC_WORKER_MODEL_{}", worker.name.to_ascii_uppercase());
    let value = match explicit {
        Some(value) => Some(value.to_string()),
        None => setting(&key)?,
    };
    match value {
        Some(value) if worker.name == "pi" && value != PI_MODEL => {
            Err(format!("Pi is pinned to {PI_MODEL}; refusing model {value}").into())
        }
        None if worker.name == "pi" => Ok(Some(PI_MODEL.into())),
        Some(value) if !plain(&value) => Err(format!("Invalid model for {}", worker.name).into()),
        value => Ok(value),
    }
}

/// The installation's free-first OpenCode pair: `opencode/NAME-free` and `opencode-go/NAME`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pair {
    pub free: String,
    pub go: String,
}

impl Pair {
    pub(super) fn parse(free: &str, go: &str) -> Result<Self> {
        let name = go
            .strip_prefix("opencode-go/")
            .filter(|n| plain(n) && !n.contains(['/', '#']) && !n.contains(char::is_whitespace))
            .ok_or(format!(
                "{GO_MODEL} must name one opencode-go/NAME model without a variant"
            ))?;
        if free != format!("opencode/{name}-free") {
            return Err(format!(
                "{FREE_MODEL} must be opencode/{name}-free, the free form of {go}"
            )
            .into());
        }
        Ok(Self {
            free: free.into(),
            go: go.into(),
        })
    }

    pub(super) fn entry_fallback(
        &self,
        binding: &ac_agents::account::Binding,
        listed: bool,
        snapshot: Option<&Value>,
    ) -> bool {
        rotation_generated::go_fallback(listed, go_credit(binding, snapshot).positive)
    }

    pub(super) fn entry_config(
        &self,
        binding: &ac_agents::account::Binding,
        listed: bool,
        snapshot: Option<&Value>,
    ) -> Value {
        self.config(self.entry_fallback(binding, listed, snapshot))
    }

    pub(super) fn go_ref(&self) -> (&'static str, &str) {
        (
            "opencode-go",
            self.go.strip_prefix("opencode-go/").unwrap_or(&self.go),
        )
    }

    pub(super) fn free_ref(&self) -> (&'static str, &str) {
        (
            "opencode",
            self.free.strip_prefix("opencode/").unwrap_or(&self.free),
        )
    }

    /// Pins the free model for the session and its small tasks, and enables the Go provider only
    /// when `fallback` holds. A provider's other models stay listed: OpenCode 2.5.1 ignores
    /// `whitelist`, so the pinned model and the pre-start check are the defence.
    pub(super) fn config(&self, fallback: bool) -> Value {
        let providers = if fallback {
            json!(["opencode", "opencode-go"])
        } else {
            json!(["opencode"])
        };
        json!({"model": self.free, "small_model": self.free, "enabled_providers": providers})
    }

    pub(super) fn go_config(&self) -> Value {
        json!({"model": self.go, "small_model": self.go, "enabled_providers": ["opencode-go"]})
    }
}

pub(super) struct Credit {
    pub positive: bool,
    pub at_ms: u64,
    pub reset: Option<u64>,
    pub now: u64,
    pub reason: &'static str,
}

pub(super) fn go_credit(binding: &ac_agents::account::Binding, snapshot: Option<&Value>) -> Credit {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let unavailable = |reason| Credit {
        positive: false,
        at_ms: 0,
        reset: None,
        now,
        reason,
    };
    let Some(feed) = snapshot else {
        return unavailable("Go quota feed is unavailable");
    };
    let accounts = rotation::accounts(feed);
    let mut matching = accounts
        .iter()
        .filter(|account| account["id"].as_str() == Some(binding.account()));
    let Some(account) = matching.next() else {
        return unavailable("no matching Go account in the quota feed");
    };
    if matching.next().is_some() {
        return unavailable("the Go account is ambiguous in the quota feed");
    }
    if account["provider"] != "go" {
        return unavailable("the Go account provider does not match");
    }
    let Some(quota) = rotation::observed(account, now) else {
        return unavailable(go_unavailable(account, now));
    };
    if !quota.positive {
        return unavailable("Go balance is exhausted");
    }
    Credit {
        positive: true,
        at_ms: quota.updated_at,
        reset: quota.reset_at,
        now,
        reason: "",
    }
}

fn go_unavailable(account: &Value, now: u64) -> &'static str {
    if !account["error"].is_null() {
        return "the Go quota read failed";
    }
    let Some(updated) = account["updated_at"].as_u64() else {
        return "the Go reading is incomplete";
    };
    let Some(windows) = account["windows"]
        .as_array()
        .filter(|rows| !rows.is_empty())
    else {
        return "the Go reading is incomplete";
    };
    if windows.len() != ac_agents::account::GO_METERS.len()
        || !ac_agents::account::GO_METERS
            .iter()
            .all(|(_, label)| windows.iter().any(|window| window["label"] == *label))
    {
        return "the Go reading is incomplete";
    }
    let mut reset = None;
    for window in windows {
        let Some(remaining) = window["remaining"]
            .as_f64()
            .filter(|value| (0.0..=100.0).contains(value))
        else {
            return "the Go reading is incomplete";
        };
        let _ = remaining;
        if let Some(at) = window.get("resets_at").filter(|at| !at.is_null()) {
            let Some(seconds) = at.as_u64() else {
                return "the Go reading is incomplete";
            };
            if seconds != 0 {
                let Some(ms) = seconds.checked_mul(1000) else {
                    return "the Go reading is incomplete";
                };
                reset = Some(reset.map_or(ms, |old: u64| old.min(ms)));
            }
        }
    }
    if reset.is_some_and(|at: u64| at <= now) {
        "the Go quota reset has passed"
    } else if now.saturating_sub(updated) > 1_200_000 || updated.saturating_sub(now) > 120_000 {
        "the Go reading is stale"
    } else {
        "the Go reading is incomplete"
    }
}

/// Only a Go model checked in the listing can be a fallback. Read before verifying the login
/// so the network wait cannot hide a change of login.
pub(super) fn entry_quotas(record: &Value) -> Option<Value> {
    if record["agent"] != "opencode" || record["go_fallback"] != true {
        return None;
    }
    overlord::quotas(record["quota_base"].as_str()?).ok()
}

pub(super) fn automatic(
    worker: &ac_agents::worker::Worker,
) -> Result<(Option<String>, Option<Pair>)> {
    automatic_named(worker, None)
}

pub(super) fn automatic_named(
    worker: &ac_agents::worker::Worker,
    entry_model: Option<&str>,
) -> Result<(Option<String>, Option<Pair>)> {
    if worker.name != "opencode" {
        let value = match entry_model {
            Some(value) => Some(named_model_value(worker, value)?),
            None => model(worker, None)?,
        };
        return Ok((value, None));
    }
    let (Some(free), Some(go)) = (setting(FREE_MODEL)?, setting(GO_MODEL)?) else {
        return Err(format!("Automatic OpenCode needs {FREE_MODEL} and {GO_MODEL}").into());
    };
    let pair = Pair::parse(&free, &go)?;
    Ok((Some(pair.free.clone()), Some(pair)))
}

pub(super) fn entry_config(
    binding: Option<&ac_agents::account::Binding>,
    pair: Option<&Pair>,
    record: &Value,
    snapshot: Option<&Value>,
) -> Option<Value> {
    let binding = binding?;
    let pair = pair?;
    let go_fallback = record["go_fallback"] == true;
    let fallback = pair.entry_fallback(binding, go_fallback, snapshot);
    let go_first = rotation_generated::go_first(false, fallback);
    Some(if go_first {
        pair.go_config()
    } else {
        pair.entry_config(binding, go_fallback, snapshot)
    })
}

pub(super) fn record_fallback(
    record: &mut Value,
    config: Option<&Value>,
    write: impl FnOnce(&str, String) -> Result<()>,
) -> Result<()> {
    let Some(config) = config else {
        return Ok(());
    };
    let fallback = config["enabled_providers"]
        .as_array()
        .is_some_and(|providers| providers.iter().any(|p| p == "opencode-go"));
    record["entry_go_fallback"] = json!(fallback);
    write("worker.json", record.to_string())
}

pub(super) fn begin(
    record: &Value,
    tree: &Path,
    files: &Path,
) -> Result<(ac_agents::Start, Option<Pair>)> {
    let worker = ac_agents::worker::worker(record["agent"].as_str().unwrap_or_default())
        .ok_or("AGENT is not a known agent")?;
    let model = record["model"].as_str();
    if worker.name == "pi" && model != Some(PI_MODEL) {
        return Err(format!("Pi starts only the recorded {PI_MODEL} model").into());
    }
    let profile = record["account_binding"]["route"]["profile"].as_str();
    let prompt = files.join("prompt.txt");
    if worker.name == "opencode"
        && (record["go_model"].is_string()
            || (record.get("worker").is_none()
                && !record["account_binding"].is_null()
                && record["model"].is_string()))
    {
        // An automatic start opens only the recorded pair, whatever the global configuration says.
        let pair = Pair::parse(
            model.unwrap_or_default(),
            record["go_model"].as_str().unwrap_or_default(),
        )
        .map_err(|e| format!("This automatic OpenCode start has no valid model pair: {e}"))?;
        // The v2 interactive command has no --model; the configuration names it.
        let go_first = rotation_generated::go_first(
            record["free_exhausted"] == true,
            record["go_fallback"] == true,
        );
        let argument = (record["account_binding"]["opencode_db"] != true).then_some(if go_first {
            pair.go.as_str()
        } else {
            pair.free.as_str()
        });
        return Ok((worker.start(tree, &prompt, argument, profile), Some(pair)));
    }
    Ok((worker.start(tree, &prompt, model, profile), None))
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod tests;
