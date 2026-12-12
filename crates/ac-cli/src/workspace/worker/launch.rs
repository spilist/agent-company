use super::Result;
use serde_json::Value;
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

pub(super) fn model(
    worker: &ac_agents::worker::Worker,
    explicit: Option<&str>,
    automatic: bool,
) -> Result<Option<String>> {
    let key = format!("AC_WORKER_MODEL_{}", worker.name.to_ascii_uppercase());
    let value = match explicit {
        Some(value) => Some(value.to_string()),
        None => std::env::var_os(&key)
            .map(|s| s.into_string().map_err(|_| format!("{key} must be UTF-8")))
            .transpose()?,
    };
    let default = worker.automatic_model.filter(|_| automatic);
    let Some(value) = value.as_deref().or(default) else {
        return Ok(None);
    };
    if value.is_empty()
        || value.trim() != value
        || value.starts_with('-')
        || value.chars().any(char::is_control)
        || value.len() > 256
    {
        return Err(format!("Invalid model for {}", worker.name).into());
    }
    if let Some((provider, _)) = default.and_then(|m| m.split_once('/'))
        && !value.split_once('/').is_some_and(|(p, m)| {
            p == provider && !m.is_empty() && !m.contains('/') && !m.contains(char::is_whitespace)
        })
    {
        return Err(format!("{key} must select a {provider} model").into());
    }
    Ok(Some(value.to_string()))
}

pub(super) fn begin(
    record: &Value,
    tree: &Path,
    files: &Path,
) -> Result<(ac_agents::Start, Option<String>)> {
    let worker = ac_agents::worker::worker(record["agent"].as_str().unwrap_or_default())
        .ok_or("AGENT is not a known agent")?;
    let fallback = worker
        .automatic_model
        .filter(|_| !record["account_binding"].is_null());
    let model = record["model"].as_str().or(fallback);
    let prompt = files.join("prompt.txt");
    if worker.name == "opencode" && record["account_binding"]["opencode_db"] == true {
        // The v2 interactive command has no --model. Restrict fallback to the measured provider.
        let config = serde_json::json!({"model": model, "enabled_providers": ["opencode-go"]});
        return Ok((worker.start(tree, &prompt, None), Some(config.to_string())));
    }
    Ok((worker.start(tree, &prompt, model), None))
}

#[test]
fn model_is_one_argument_even_when_the_cli_has_a_default() {
    for worker in ac_agents::worker::WORKERS {
        for value in ["first", "second model"] {
            let chosen = model(worker, Some(value), false).unwrap();
            let start = worker.start(Path::new("/tree"), Path::new("/prompt"), chosen.as_deref());
            assert_eq!(start.argv.iter().filter(|a| *a == "--model").count(), 1);
            assert_eq!(start.argv[2], value);
        }
    }
    let opencode = ac_agents::worker::worker("opencode").unwrap();
    let named = opencode.start(Path::new("/tree"), Path::new("/prompt"), None);
    assert_eq!(&named.argv[1..4], ["--auto", "--standalone", "--prompt"]);
    assert!(model(opencode, Some("other/foo"), true).is_err());
    assert_eq!(
        model(opencode, Some("opencode-go/foo"), true)
            .unwrap()
            .as_deref(),
        Some("opencode-go/foo")
    );
}
