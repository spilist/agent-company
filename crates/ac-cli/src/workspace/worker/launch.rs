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

/// The paid Go model of the installation's OpenCode pair.
const GO_MODEL: &str = "AC_WORKER_MODEL_OPENCODE";
/// The free model of the same pair, tried first.
const FREE_MODEL: &str = "AC_WORKER_FREE_MODEL_OPENCODE";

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

    /// A known-exhausted free day starts on the paired Go model with only its provider.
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
    let profile = record["account_binding"]["route"]["profile"].as_str();
    let prompt = files.join("prompt.txt");
    if worker.name == "opencode" && !record["account_binding"].is_null() {
        // An automatic start opens only the recorded pair, whatever the global configuration says.
        let pair = Pair::parse(
            model.unwrap_or_default(),
            record["go_model"].as_str().unwrap_or_default(),
        )
        .map_err(|e| format!("This automatic OpenCode start has no valid model pair: {e}"))?;
        // The v2 interactive command has no --model; the configuration names it. A legacy
        // login still names the model explicitly, so a known-exhausted start passes Go.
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

#[test]
fn model_is_one_argument_even_when_the_cli_has_a_default() {
    for worker in ac_agents::worker::WORKERS {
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
    record["free_exhausted"] = json!(true);
    let (start, parsed) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert_eq!(&start.argv[1..3], ["--model", go]);
    assert!(!start.argv.iter().any(|argument| argument == free));
    assert_eq!(parsed.unwrap(), pair);
}
