mod config;
mod http;
mod smoke;
pub(crate) mod types;
mod verify;

pub use smoke::run as smoke;
pub(crate) use types::HELP;

use std::{collections::BTreeMap, io::Write, path::Path};
use types::{ContractResult, Options};

pub(super) fn terminals_enabled(settings: &str, overlord: &str) -> bool {
    config::enabled(settings, overlord)
}

fn read_settings(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|_| "terminal settings: could not be read".to_owned())
}

pub(super) fn enforce(endpoint: &str, settings: &Path, overlord: &Path) -> Result<String, String> {
    let settings_text = read_settings(settings)?;
    let overlord_text = config::read_optional(overlord).map_err(|error| error.stage)?;
    if !config::enabled(&settings_text, &overlord_text) {
        return Ok("terminals are not enabled on this machine".into());
    }
    let options = Options {
        endpoint: endpoint.to_owned(),
        settings: settings.to_owned(),
        overlord_config: overlord.to_owned(),
        allow_http: false,
        peer_map: BTreeMap::new(),
    };
    verify::check(&options).map_err(|error| {
        format!(
            "{} — {} (terminal-check exit {})",
            error.stage,
            error.failure.reason(),
            error.failure.code()
        )
    })
}

pub(super) fn smoke_gate(
    endpoint: &str,
    settings: &Path,
    overlord: &Path,
) -> Result<String, String> {
    let settings_text = read_settings(settings)?;
    let overlord_text = config::read_optional(overlord).map_err(|error| error.stage)?;
    if !config::enabled(&settings_text, &overlord_text) {
        return Ok("terminals are not enabled on this machine".into());
    }
    let options = Options {
        endpoint: endpoint.to_owned(),
        settings: settings.to_owned(),
        overlord_config: overlord.to_owned(),
        allow_http: false,
        peer_map: BTreeMap::new(),
    };
    let contract = config::load(
        &options.endpoint,
        &settings_text,
        &overlord_text,
        false,
        &BTreeMap::new(),
    )
    .map_err(|error| format!("{} — {}", error.stage, error.failure.reason()))?;
    smoke::run_contract(&contract)
        .map_err(|error| format!("{} — {}", error.stage, error.failure.reason()))
}

fn exit(result: ContractResult<String>) -> ! {
    let code = match result {
        Ok(summary) => {
            println!("{summary}");
            0
        }
        Err(error) => {
            println!("{} — {}", error.stage, error.failure.reason());
            error.failure.code()
        }
    };
    let _ = std::io::stdout().flush();
    std::process::exit(code)
}

pub fn run(args: &[&str]) -> super::Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        println!("{HELP}");
        return Ok(());
    }
    let parsed = types::options(args)?;
    exit(verify::check(&parsed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::{CheckError, Failure};

    #[test]
    fn failures_keep_their_existing_exit_codes() {
        assert_eq!(Failure::Mismatch.code(), 1);
        assert_eq!(Failure::Unknown.code(), 2);
        assert_eq!(
            CheckError::new(Failure::Unknown, "stage").to_string(),
            "stage — could not verify"
        );
    }
}
