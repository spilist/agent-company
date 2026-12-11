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

pub(super) fn begin(agent: &Value, tree: &Path, files: &Path) -> Result<ac_agents::Start> {
    if agent == "opencode" {
        return Ok(ac_agents::Start {
            cwd: tree.into(),
            argv: vec![
                "opencode".into(),
                "--auto".into(),
                "--prompt".into(),
                format!(
                    "Read the file {} and do what it says.",
                    files.join("prompt.txt").display()
                )
                .into(),
            ],
            env: &[],
        });
    }
    if agent == "muse" {
        return Ok(ac_agents::Start {
            cwd: tree.into(),
            argv: vec![
                "muse".into(),
                "--yolo".into(),
                "--workspace".into(),
                tree.as_os_str().into(),
                format!(
                    "Read the file {} and do what it says.",
                    files.join("prompt.txt").display()
                )
                .into(),
            ],
            env: &[],
        });
    }
    let agent = ac_agents::agent(agent.as_str().unwrap_or_default());
    let agent = agent.ok_or("AGENT is not a known agent")?;
    Ok(agent.interactive(tree, &files.join("prompt.txt")))
}
