use super::super::{Result, agy};
use serde_json::Value;
use std::path::Path;

pub(in crate::workspace::worker) fn spawn(
    mut command: std::process::Command,
    record: &Value,
    files: &Path,
    tree: &Path,
    write: impl Fn(&str, String) -> Result<()>,
    record_not_started: impl Fn(String) -> Result<()>,
) -> Result<()> {
    let acp_prompt = (record["agent"] == "agy").then(|| ac_agents::told(&files.join("prompt.txt")));
    if acp_prompt.is_some() {
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped());
    }
    let spawned = command.spawn();
    let (status, turn) = match spawned {
        Ok(mut child) => {
            if let Err(error) = write("agent", child.id().to_string()) {
                // A child without its PID record cannot be followed by the starter.
                let _ = child.kill();
                let _ = child.wait();
                record_not_started(error.to_string())?;
                return Err(error);
            }
            let turn = acp_prompt
                .map(|prompt| {
                    agy::run(
                        &mut child,
                        files,
                        tree,
                        record["model"].as_str(),
                        &prompt.to_string_lossy(),
                    )
                })
                .transpose();
            let code = child.wait()?.code();
            (code.map_or("signal".into(), |code| code.to_string()), turn)
        }
        Err(error) => {
            record_not_started(error.to_string())?;
            return Err(error.into());
        }
    };
    write("status", status)?;
    turn.map(|_| ())
}
