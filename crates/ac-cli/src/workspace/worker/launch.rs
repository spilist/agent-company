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

pub(super) fn begin(
    agent: &Value,
    tree: &Path,
    files: &Path,
    automatic: bool,
) -> Result<ac_agents::Start> {
    let worker = ac_agents::worker::worker(agent.as_str().unwrap_or_default())
        .ok_or("AGENT is not a known agent")?;
    Ok(worker.start(tree, &files.join("prompt.txt"), automatic))
}
