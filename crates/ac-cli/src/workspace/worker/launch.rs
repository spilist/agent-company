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
/// built-in default; the other CLIs follow the entry model, setting or CLI default.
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
            Some(value) if !plain(value) => {
                return Err(format!("Invalid model for {}", worker.name).into());
            }
            Some(value) => Some(value.to_owned()),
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

pub(super) fn named_model(
    worker: &ac_agents::worker::Worker,
    explicit: Option<&str>,
    entry_model: Option<&str>,
) -> Result<Option<String>> {
    if explicit.is_some() || entry_model.is_none() {
        return model(worker, explicit);
    }
    let value = entry_model.unwrap();
    if !plain(value) {
        return Err(format!("Invalid model for {}", worker.name).into());
    }
    Ok(Some(value.to_owned()))
}

/// The model for a direct requested start: named OpenCode entries use the standalone path and
/// refuse an unsupported `:MODEL` in this slice; other entries keep the existing precedence.
pub(super) fn direct_model(
    worker: &ac_agents::worker::Worker,
    named: bool,
    explicit: Option<&str>,
    entry_model: Option<&str>,
) -> Result<Option<String>> {
    if worker.name == "opencode" && explicit.is_none() {
        return Ok(None);
    }
    if worker.name == "opencode" && named {
        return Err("OpenCode direct starts do not accept --model in this slice; omit MODEL or use the CLI-scoped pair".into());
    }
    named_model(worker, explicit, entry_model)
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
        let argument =
            (record["account_binding"]["opencode_db"] != true).then_some(pair.free.as_str());
        return Ok((worker.start(tree, &prompt, argument, None), Some(pair)));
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
    let direct = json!({"agent":"opencode","worker":"opencode","account_binding":{"agent":"opencode","account":"go:a","home":"/home"}});
    let (start, parsed) = begin(&direct, Path::new("/tree"), Path::new("/files")).unwrap();
    assert!(parsed.is_none());
    assert!(
        start.argv.contains(&"--standalone".into()),
        "{:?}",
        start.argv
    );
    assert!(!start.argv.contains(&"--model".into()), "{:?}", start.argv);
}
