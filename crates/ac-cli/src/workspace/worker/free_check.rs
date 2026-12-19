//! Before an automatic OpenCode start, the models the start configuration pins must be listed
//! exactly by the bound login's OpenCode. No model is called; a failure excludes OpenCode from this
//! choice and opens nothing paid. Exhaustion during a session is the installed plugin's.
use super::launch::Pair;
use ac_agents::account::Binding;
use std::time::Duration;

/// The legacy seat runner's bound on its pre-start OpenCode call.
const LIMIT: Duration = Duration::from_secs(60);

/// The models a start pins: the free model (or only Go for a Go-first start), and the Go model
/// when the fallback opens.
fn missing<'a>(listing: &str, pair: &'a Pair, fallback: bool, go_first: bool) -> Option<&'a str> {
    let lines: Vec<_> = listing.lines().map(str::trim).collect();
    if go_first {
        return (!lines.contains(&pair.go.as_str())).then_some(pair.go.as_str());
    }
    [
        Some(pair.free.as_str()),
        fallback.then_some(pair.go.as_str()),
    ]
    .into_iter()
    .flatten()
    .find(|model| !lines.contains(model))
}

pub(super) fn check(
    binding: &Binding,
    pair: &Pair,
    fallback: bool,
    go_first: bool,
) -> Result<(), String> {
    let cwd = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut command = binding.command("opencode").map_err(|e| e.to_string())?;
    let config = if go_first {
        pair.go_config()
    } else {
        pair.config(fallback)
    };
    command
        .current_dir(cwd.path())
        .arg("models")
        .args(binding.opencode_db().then_some("--standalone"))
        .env("OPENCODE_CONFIG_CONTENT", config.to_string());
    let listing = crate::workspace::landing::bounded_for(command, &[], LIMIT)
        .map_err(|e| format!("model list unavailable: {e}"))?;
    match missing(&String::from_utf8_lossy(&listing), pair, fallback, go_first) {
        Some(model) => Err(format!("model mismatch: {model} is not listed")),
        None => Ok(()),
    }
}

#[test]
fn only_an_exact_line_for_each_pinned_model_passes() {
    let pair = Pair::parse(
        "opencode/deepseek-v4.1-flash-free",
        "opencode-go/deepseek-v4.1-flash",
    )
    .unwrap();
    let both = "opencode/deepseek-v4.1-flash-free\nopencode-go/deepseek-v4.1-flash\n";
    assert_eq!(missing(both, &pair, true, false), None);
    assert_eq!(
        missing("opencode/deepseek-v4.1-flash-free\n", &pair, false, false),
        None
    );
    assert_eq!(
        missing("opencode/deepseek-v4.1-flash-free\n", &pair, true, false),
        Some("opencode-go/deepseek-v4.1-flash")
    );
    assert_eq!(
        missing("opencode-go/deepseek-v4.1-flash\n", &pair, true, true),
        None
    );
    assert_eq!(
        missing("opencode/deepseek-v4.1-flash-free\n", &pair, true, true),
        Some("opencode-go/deepseek-v4.1-flash")
    );
    for listing in [
        "",
        "opencode/deepseek-v4.1-flash-free-2\n",
        "opencode/deepseek-v4.1-flash\n",
        "x opencode/deepseek-v4.1-flash-free\n",
    ] {
        assert_eq!(
            missing(listing, &pair, false, false),
            Some("opencode/deepseek-v4.1-flash-free"),
            "{listing}"
        );
    }
}
