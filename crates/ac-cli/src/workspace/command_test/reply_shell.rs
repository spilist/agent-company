use super::{Workspace, hook, quiet, said};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

pub(super) const FORM: &str = "in single quotes";
const INCIDENT_TEXT: &str = "확인했다; 다시 본다 (두 번) it's done";

fn incident_command(thread: &str) -> String {
    format!("ac workspace reply {thread} \"{INCIDENT_TEXT}\"")
}

pub(super) fn installed_sh_bash_and_zsh_if_present() -> Vec<PathBuf> {
    let shells: Vec<_> = ["sh", "bash", "zsh"]
        .iter()
        .filter_map(|name| {
            ["/bin", "/usr/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(name))
                .find(|path| path.exists())
        })
        .collect();
    assert!(shells.len() >= 2, "sh and bash are required");
    shells
}

pub(super) fn chained_reply_is_denied_with_the_form(w: &Workspace, thread: &str) {
    let chained = format!("ac workspace reply {thread} 'ok'; touch chained");
    let event = json!({"tool_name":"Bash","tool_input":{"command":chained}});
    let denied: Value = serde_json::from_str(&said(hook(w, "PreToolUse", event))).unwrap();
    let decision = &denied["hookSpecificOutput"];
    assert_eq!(decision["permissionDecision"], "deny");
    let reason = decision["permissionDecisionReason"].as_str().unwrap();
    assert!(reason.contains(FORM), "{reason}");
}

fn run_in(shell: &Path, w: &Workspace, thread: &str) -> Output {
    Command::new(shell)
        .args(["-c", &incident_command(thread)])
        .env("PATH", w.directory.path().join("hook-bin"))
        .env("XDG_RUNTIME_DIR", w.directory.path().join("run"))
        .env_remove("AC_WORKSPACE_ENDPOINT")
        .env_remove("AC_SESSION_CREDENTIAL")
        .env("AC_REPLY_KEY", "reply-retry-fixture")
        .output()
        .unwrap()
}

pub(super) fn incident_reply_passes_the_gate_and_runs(
    w: &Workspace,
    thread: &str,
    shell: &Path,
) -> Output {
    let event = json!({"tool_name":"Bash","tool_input":{"command":incident_command(thread)}});
    quiet(w, "PreToolUse", event, "the incident's reply command");
    run_in(shell, w, thread)
}

pub(super) fn arrives_as_quoted_and_replays_alike_in_every_shell(
    w: &Workspace,
    thread: &str,
    shells: &[PathBuf],
    first: &Output,
) {
    let recorded = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["thread"] == thread && c["body"] == INCIDENT_TEXT);
    assert!(recorded, "the reply text arrives exactly as quoted");
    for shell in shells {
        let replay = run_in(shell, w, thread);
        let stderr = String::from_utf8_lossy(&replay.stderr);
        assert!(replay.status.success(), "{shell:?}: {stderr}");
        assert_eq!(first.stdout, replay.stdout, "{shell:?} replays one receipt");
    }
}
