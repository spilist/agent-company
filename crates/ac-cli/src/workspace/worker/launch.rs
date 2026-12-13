use super::Result;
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

    /// Opens only the pair: the free model first, and its paid Go form when `fallback` holds.
    pub(super) fn config(&self, fallback: bool) -> Value {
        let id = |model: &str| model.split_once('/').map_or("", |(_, m)| m).to_owned();
        let mut config = json!({
            "model": self.free,
            "enabled_providers": ["opencode"],
            "provider": {"opencode": {"whitelist": [id(&self.free)]}},
        });
        if fallback {
            config["enabled_providers"] = json!(["opencode", "opencode-go"]);
            config["provider"]["opencode-go"] = json!({"whitelist": [id(&self.go)]});
        }
        config
    }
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
) -> Result<(ac_agents::Start, Option<String>)> {
    let worker = ac_agents::worker::worker(record["agent"].as_str().unwrap_or_default())
        .ok_or("AGENT is not a known agent")?;
    let model = record["model"].as_str();
    let prompt = files.join("prompt.txt");
    if worker.name == "opencode" && !record["account_binding"].is_null() {
        // An automatic start opens only the recorded pair, whatever the global configuration says.
        let pair = Pair::parse(
            model.unwrap_or_default(),
            record["go_model"].as_str().unwrap_or_default(),
        )
        .map_err(|e| format!("This automatic OpenCode start has no valid model pair: {e}"))?;
        let config = pair.config(record["go_fallback"] == true).to_string();
        // The v2 interactive command has no --model; the configuration names it.
        let argument =
            (record["account_binding"]["opencode_db"] != true).then_some(pair.free.as_str());
        return Ok((worker.start(tree, &prompt, argument), Some(config)));
    }
    Ok((worker.start(tree, &prompt, model), None))
}

#[test]
fn model_is_one_argument_even_when_the_cli_has_a_default() {
    for worker in ac_agents::worker::WORKERS {
        for value in ["first", "second model"] {
            let chosen = model(worker, Some(value)).unwrap();
            let start = worker.start(Path::new("/tree"), Path::new("/prompt"), chosen.as_deref());
            assert_eq!(start.argv.iter().filter(|a| *a == "--model").count(), 1);
            assert_eq!(start.argv[2], value);
        }
    }
    let opencode = ac_agents::worker::worker("opencode").unwrap();
    let named = opencode.start(Path::new("/tree"), Path::new("/prompt"), None);
    assert_eq!(&named.argv[1..4], ["--auto", "--standalone", "--prompt"]);
    assert!(model(opencode, Some("-x")).is_err());
}

#[test]
fn only_the_same_model_pair_opens_and_go_only_with_a_known_balance() {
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
    assert_eq!(
        pair.config(false),
        json!({"model":free,"enabled_providers":["opencode"],
               "provider":{"opencode":{"whitelist":["deepseek-v4.1-flash-free"]}}})
    );
    assert_eq!(
        pair.config(true),
        json!({"model":free,"enabled_providers":["opencode","opencode-go"],
               "provider":{"opencode":{"whitelist":["deepseek-v4.1-flash-free"]},
                           "opencode-go":{"whitelist":["deepseek-v4.1-flash"]}}})
    );
    // A record from an older release names one Go model and no pair: it is refused, not guessed.
    let old = json!({"agent":"opencode","model":"opencode-go/kimi-k3","account_binding":{"opencode_db":true}});
    assert!(begin(&old, Path::new("/tree"), Path::new("/files")).is_err());
    let mut record = json!({"agent":"opencode","model":free,"go_model":go,"go_fallback":false,
                            "account_binding":{"opencode_db":true}});
    let (start, config) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert!(!start.argv.contains(&"--model".into()));
    assert_eq!(config.unwrap(), pair.config(false).to_string());
    record["account_binding"]["opencode_db"] = json!(false);
    record["go_fallback"] = json!(true);
    let (start, config) = begin(&record, Path::new("/tree"), Path::new("/files")).unwrap();
    assert_eq!(&start.argv[1..3], ["--model", free]);
    assert_eq!(config.unwrap(), pair.config(true).to_string());
}
