mod config;
mod http;
mod smoke;
pub(crate) mod types;
mod verify;

pub use smoke::run as smoke;
pub(crate) use types::HELP;

use std::{collections::BTreeMap, io::Write, path::Path};
use types::ContractResult;

pub(super) fn terminals_enabled(settings: &str, overlord: &str) -> bool {
    config::enabled(settings, overlord)
}

#[derive(PartialEq, Eq)]
pub(super) struct UpgradeTarget(Option<config::Contract>);

pub(super) fn upgrade_target(
    endpoint: Option<&str>,
    settings: &Path,
    overlord: &Path,
) -> Result<UpgradeTarget, String> {
    let settings_text = config::read_required(settings).map_err(|error| error.stage)?;
    let overlord_text = config::read_optional(overlord).map_err(|error| error.stage)?;
    if !config::enabled(&settings_text, &overlord_text) {
        config::server_origins(&settings_text)?;
        return Ok(UpgradeTarget(None));
    }
    let endpoint = endpoint
        .map(str::to_owned)
        .or_else(|| std::env::var("AC_UPGRADE_ENDPOINT").ok())
        .filter(|endpoint| !endpoint.is_empty())
        .ok_or("This Overlord-enabled upgrade needs the current ENDPOINT as its fifth argument or AC_UPGRADE_ENDPOINT")?;
    let target = config::load(
        &endpoint,
        &settings_text,
        &overlord_text,
        false,
        &BTreeMap::new(),
    )
    .map_err(|error| error.to_string())?;
    if target.controller_origin.is_none() {
        return Err("Terminal-enabled upgrade needs AC_ORIGIN for the workspace service".into());
    }
    Ok(UpgradeTarget(Some(target)))
}

impl UpgradeTarget {
    pub(super) fn confirm(self, installed: Self) -> Result<(), String> {
        if self != installed {
            return Err("Terminal configuration changed during upgrade".into());
        }
        if let Some(contract) = self.0 {
            verify::routes(&contract).map_err(|error| {
                format!("{error} (terminal-check exit {})", error.failure.code())
            })?;
            smoke::run_contract(&contract).map_err(|error| error.to_string())?;
        }
        Ok(())
    }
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
