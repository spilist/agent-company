use super::{Result, overlord, rotation, rotation_generated};
use serde_json::{Value, json};
use std::path::Path;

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

pub(super) struct PiCredential {
    path: std::path::PathBuf,
}

impl Drop for PiCredential {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub(super) fn configure_pi_credential(
    command: &mut std::process::Command,
    key: &str,
) -> Result<PiCredential> {
    use std::io::Write;

    let mut file = tempfile::Builder::new()
        .prefix("ac-pi-credential-")
        .tempfile()?;
    file.write_all(key.as_bytes())?;
    file.flush()?;
    let (file, path) = file.keep()?;
    drop(file);
    command.env("AC_PI_CREDENTIAL_FILE", &path);
    Ok(PiCredential { path })
}

/// The paid Go model of the installation's OpenCode pair.
const GO_MODEL: &str = "AC_WORKER_MODEL_OPENCODE";
/// The free model of the same pair, tried first.
const FREE_MODEL: &str = "AC_WORKER_FREE_MODEL_OPENCODE";
const PI_MODEL: &str = "deepseek/deepseek-v4.1-flash-eco";

fn setting(key: &str) -> Result<Option<String>> {
    std::env::var_os(key)
        .map(|s| s.into_string().map_err(|_| format!("{key} must be UTF-8")))
        .transpose()
        .map_err(Into::into)
}

fn plain(value: &str) -> bool {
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

    pub(super) fn entry_config(
        &self,
        binding: &ac_agents::account::Binding,
        listed: bool,
        snapshot: Option<&Value>,
    ) -> Value {
        let positive = snapshot
            .and_then(|feed| {
                rotation::matching_account(rotation::accounts(feed), binding.account(), "go")
            })
            .and_then(|account| {
                let now = std::time::UNIX_EPOCH.elapsed().ok()?.as_millis() as u64;
                rotation::observed(account, now)
            })
            .is_some_and(|quota| quota.positive);
        self.config(rotation_generated::go_fallback(listed, positive))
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
}

/// Only a Go model checked in the listing can be a fallback. Read before verifying the login
/// so the network wait cannot hide a change of login.
pub(super) fn entry_quotas(record: &Value) -> Option<Value> {
    if record["agent"] != "opencode" || record["go_fallback"] != true {
        return None;
    }
    overlord::quotas(record["quota_base"].as_str()?).ok()
}

/// What an automatic start of WORKER uses. OpenCode needs the installation's pair and has no
/// built-in default; the other CLIs follow their setting or the CLI default.
pub(super) fn automatic(
    worker: &ac_agents::worker::Worker,
) -> Result<(Option<String>, Option<Pair>)> {
    if worker.name != "opencode" {
        return Ok((model(worker, None)?, None));
    }
    let (Some(free), Some(go)) = (setting(FREE_MODEL)?, setting(GO_MODEL)?) else {
        return Err(format!("Automatic OpenCode needs {FREE_MODEL} and {GO_MODEL}").into());
    };
    let pair = Pair::parse(&free, &go)?;
    Ok((Some(pair.free.clone()), Some(pair)))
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
        return Ok((worker.start(tree, &prompt, argument, None), Some(pair)));
    }
    Ok((worker.start(tree, &prompt, model, profile), None))
}

#[test]
fn model_is_one_argument_even_when_the_cli_has_a_default() {
    for worker in ac_agents::worker::WORKERS {
        if worker.name == "pi" {
            continue;
        }
        for value in ["first", "second model"] {
            let chosen = model(worker, Some(value)).unwrap();
            let (tree, prompt) = (Path::new("/tree"), Path::new("/prompt"));
            let start = worker.start(tree, prompt, chosen.as_deref(), Some("named"));
            assert_eq!(start.argv.iter().filter(|a| *a == "--model").count(), 1);
            assert_eq!(start.argv[2], value);
            let profile: Vec<_> = start.argv[3..5].iter().collect();
            let declared = worker.profile_arg.is_some();
            assert_eq!(profile == ["--profile", "named"], declared);
            assert_eq!(start.argv.contains(&"named".into()), declared);
        }
    }
    let opencode = ac_agents::worker::worker("opencode").unwrap();
    let named = opencode.start(Path::new("/tree"), Path::new("/prompt"), None, None);
    assert_eq!(&named.argv[1..4], ["--auto", "--standalone", "--prompt"]);
    assert!(model(opencode, Some("-x")).is_err());
    let pi = ac_agents::worker::worker("pi").unwrap();
    assert_eq!(model(pi, None).unwrap().as_deref(), Some(PI_MODEL));
    assert_eq!(
        model(pi, Some(PI_MODEL)).unwrap().as_deref(),
        Some(PI_MODEL)
    );
    assert!(model(pi, Some("another/model")).is_err());
    let start = pi.start(
        Path::new("/tree"),
        Path::new("/prompt"),
        Some(PI_MODEL),
        None,
    );
    assert_eq!(start.argv.iter().filter(|arg| *arg == "--model").count(), 1);
    assert!(
        start
            .argv
            .windows(2)
            .any(|pair| pair == ["--provider", "opengateway"])
    );
}

#[test]
fn only_the_same_model_pair_opens_and_keeps_the_complete_free_name() {
    let free = "opencode/deepseek-v4.1-flash-free";
    let go = "opencode-go/deepseek-v4.1-flash";
    let pair = Pair::parse(free, go).unwrap();
    for (free, go) in [
        ("opencode/kimi-k3-free", go),
        (free, "opencode-go/kimi-k3"),
        (free, "opencode/deepseek-v4.1-flash"),
        ("opencode-go/deepseek-v4.1-flash-free", go),
        (
            "opencode/deepseek-v4.1-flash#high-free",
            "opencode-go/deepseek-v4.1-flash#high",
        ),
        ("opencode/a/b-free", "opencode-go/a/b"),
        ("opencode/-free", "opencode-go/"),
    ] {
        assert!(Pair::parse(free, go).is_err(), "{free} {go}");
    }
    // The child fixtures use custom-free, with no version or hyphen before the suffix.
    for fallback in [false, true] {
        let config = pair.config(fallback);
        assert_eq!(config["model"], free);
        assert_eq!(config["small_model"], free);
    }
    // A record from an older release names one Go model and no pair: it is refused, not guessed.
    let old = json!({"agent":"opencode","model":"opencode-go/kimi-k3","account_binding":{"opencode_db":true}});
    assert!(begin(&old, Path::new("/tree"), Path::new("/files")).is_err());
    let mut record = json!({"agent":"opencode","model":free,"go_model":go,"go_fallback":false,
                            "account_binding":{"opencode_db":true}});
    let (start, parsed) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert!(!start.argv.contains(&"--model".into()));
    assert_eq!(parsed.unwrap(), pair);
    record["account_binding"]["opencode_db"] = json!(false);
    record["go_fallback"] = json!(true);
    let (start, parsed) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert_eq!(&start.argv[1..3], ["--model", free]);
    assert_eq!(parsed.unwrap(), pair);
}

#[test]
fn pi_concurrency_accepts_only_the_bounded_integer() {
    assert_eq!(validate_pi_concurrency("1").unwrap(), "1");
    assert_eq!(validate_pi_concurrency("1024").unwrap(), "1024");
    for invalid in ["", "0", "1025", "-1", "2.0", "two"] {
        assert!(validate_pi_concurrency(invalid).is_err(), "{invalid}");
    }
    assert_eq!(
        recorded_pi_concurrency(&json!({"pi_concurrency": "7"})).unwrap(),
        Some("7".into())
    );
    assert!(recorded_pi_concurrency(&json!({"pi_concurrency": 7})).is_err());
    assert_eq!(recorded_pi_concurrency(&json!({})).unwrap(), None);
}

#[cfg(unix)]
#[test]
fn pi_worker_marker_and_concurrency_reach_the_spawned_environment() {
    let mut command = std::process::Command::new("/usr/bin/env");
    command.env_clear();
    configure_pi_environment(
        &mut command,
        Some("2"),
        Path::new("/managed/pi"),
        Some(std::ffi::OsStr::new("/custom/overlord.sock")),
    );
    let output = command.output().unwrap();
    assert!(output.status.success());
    let environment = String::from_utf8(output.stdout).unwrap();
    assert!(environment.lines().any(|line| line == "AC_WORKER_PI=1"));
    assert!(
        environment
            .lines()
            .any(|line| line == "AC_WORKER_CONCURRENCY_PI=2")
    );
    assert!(environment.lines().any(|line| {
        line == "NODE_OPTIONS=--import=\"/managed/pi/extensions/ac-credential.mjs\""
    }));
    assert!(
        environment
            .lines()
            .any(|line| line == "OVERLORD_SOCK=/custom/overlord.sock")
    );
}

#[test]
fn pi_credential_uses_a_private_file_instead_of_environment() {
    use std::os::unix::fs::PermissionsExt;

    let mut command = std::process::Command::new("/usr/bin/env");
    command.env_clear();
    let credential = configure_pi_credential(&mut command, "synthetic-key").unwrap();
    let mode = std::fs::metadata(&credential.path)
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0);
    assert_eq!(std::fs::read(&credential.path).unwrap(), b"synthetic-key");
    assert!(command.get_envs().any(|(name, value)| {
        name == "AC_PI_CREDENTIAL_FILE"
            && value.and_then(|value| value.to_str()) == credential.path.to_str()
    }));
    assert!(
        command
            .get_envs()
            .all(|(name, _)| name != "OPENGATEWAY_API_KEY")
    );
    let path = credential.path.clone();
    drop(credential);
    assert!(!path.exists());
}
