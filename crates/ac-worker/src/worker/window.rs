//! The part of a start that needs no workspace authority: a slot, the prompt, a window and the
//! typed enter line. A local start and a peer start both use it.
use super::{Result, launch::begin, slot_files};
use crate::{delivery::overlord, slots};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) enum Window {
    Started(Value, PathBuf),
    Held(Value),
}

pub(super) struct WindowStart<'a> {
    pub name: &'a str,
    pub task: &'a str,
    pub endpoint: &'a str,
    pub target: &'a str,
    pub base: &'a str,
    pub checkout: &'a Path,
    pub key: &'a Path,
    pub tail: &'a str,
    pub store: Option<&'a Path>,
}

pub(super) fn window(
    s: WindowStart<'_>,
    mut record: Value,
    admitted: &super::admission::Admitted,
) -> Result<Window> {
    let (name, task, endpoint, target, base, checkout, key, tail, store) = (
        s.name, s.task, s.endpoint, s.target, s.base, s.checkout, s.key, s.tail, s.store,
    );
    record["agent"] = json!(admitted.cli());
    if let Some(model) = admitted.model() {
        record["model"] = json!(model);
    }
    if let Some(store) = store {
        record["store"] = json!(store);
    }
    let claim = slots::claim(checkout, name, "HEAD")?;
    let token = claim["token"].as_str().unwrap_or_default();
    let tree = fs::canonicalize(claim["tree"].as_str().unwrap_or_default())?;
    let files = tree.join(".worker");
    fs::create_dir(&files)?;
    fs::write(files.join(".gitignore"), "*\n")?;
    let ac = std::env::current_exe()?;
    // The installer retains only two releases. A prompt can outlive both.
    let client = ac
        .ancestors()
        .nth(2)
        .filter(|dir| dir.ends_with("runtime/releases"))
        .and_then(Path::parent)
        .map(|runtime| runtime.join("current/ac"))
        .filter(|path| path.canonicalize().is_ok_and(|target| target == ac));
    let client = client.as_deref().unwrap_or(&ac).display();
    let (ac, key, at, folder) = (ac.display(), key.display(), tree.display(), files.display());
    // Every repository gets this head, so it names nothing that only ac's checkout holds.
    let mut prompt = format!(
        "You are worker session {name} of the workspace of the repository checked out at {at}, started for task {task}. AC is `{client}`, ENDPOINT is `{endpoint}`, KEY is {key} and TASK is {task}.
Wait until the file {key} exists; it is your credential file. Write request files in {folder}.
Follow the checkout's own AGENTS.md (or README) for how to work, verify and publish, and keep your work inside {at} and any slot you claim: no other checkout is yours.
`AC workspace task ENDPOINT KEY TASK` is the consistent workspace snapshot narrowed to TASK, its source conversations and the main's instructions for this reader. It holds TASK in journal.tasks, the numbered requirements of its last revision being the conditions, and its conversation in threads under target {{\"kind\":\"task\",\"id\":TASK}}. `AC workspace show ENDPOINT KEY` still returns the whole workspace. `AC workspace describe take comment question report wait acknowledge` gives each request, sent as a file with `AC workspace apply ENDPOINT KEY FILE`.
After taking TASK and again immediately before reporting, refresh task. For every TASK thread with session {name}, read the full body of each incoming comment (match comments.thread to threads.id), inspect attachments and apply corrections. With your own KEY, acknowledge each incoming message you read using thread, comment (its id) and digest (amended.digest if present, otherwise source.snapshot) from that reading. A task read retries a timed-out or unreadable response once and records both attempts in its read field when only the retry succeeds. Use a fresh request key per version. On a missing read or further edit, repeat this check and update your evidence before retrying.
Take TASK, comment your plan on its conversation, do the work, then report one evidence entry per condition, the commit if you made one and the check you ran as gate. Raise an act that cannot be undone on the conversation instead of doing it.
After you take TASK there is no time or turn limit: keep working through as many tool calls as it takes until you have sent the report or a wait, and a large task is never a reason to stop. A long design, a slow check or a big diff is not a block: run slow checks as background tasks and wait on their handle, commit partial work and say progress with a comment. A plan, a progress note or a final message without a report or a wait is a failure, not an ending.
Send wait only for a recorded counterpart: a predecessor task in after, your open question, your saved commit, or an earlier hold; uncertain stays with main. Without one the task returns ready for another member, and a second return goes to main; never wait for size, time or doubt.
Only the wait for the credential file is bounded: two minutes, then say so in the terminal and stop. End your turn only after the report or the wait.
You may use subagents for independent parts and for read-only review that does not replace the main's or commander's review; you decide when to split. If one cannot start or fails, say so on the conversation rather than hiding it.
"
    );
    prompt.push_str(tail);
    let files = files.join(slot_files::CONTROL);
    fs::create_dir(&files)?;
    fs::write(files.join("prompt.txt"), prompt)?;
    let request = format!("acw-{:x}", std::time::UNIX_EPOCH.elapsed()?.as_nanos());
    record["request"] = json!(request);
    if record["agent"] == "pi" {
        record["pi_concurrency"] =
            json!(super::launch::pi_concurrency()?.unwrap_or_else(|| "1".into()));
    }
    record["quota_base"] = json!(base);
    let (begun, _) = begin(&record, &tree, &files)?;
    let cwd = begun.cwd.to_string_lossy();
    let save = |record: &Value| {
        let saved = slot_files::write(token, files.join("worker.json"), record.to_string());
        slots::moved();
        saved
    };
    let release_slot = || slots::release(token, false);
    save(&record)?;
    let release = |error: String| -> Result<Window> {
        release_slot()?;
        Err(format!("No window was created; the slot is released: {error}").into())
    };
    if let Some(hold) = super::machines::network::before_start(&record)? {
        release_slot()?;
        return Ok(Window::Held(hold));
    }
    let pane = match overlord::create(base, &request, target, &cwd) {
        Ok(pane) => pane,
        Err(overlord::CreateError::Down(error)) => return release(error.to_string()),
        Err(overlord::CreateError::Refused(error)) => return release(error.to_string()),
        Err(overlord::CreateError::Uncertain(error)) => {
            return Err(
                format!("Window creation is uncertain; the slot stays held: {error}").into(),
            );
        }
    };
    let listed = overlord::sessions(base)?;
    let mut shells = listed
        .iter()
        .filter(|p| p.agent == "shell" && p.started.is_some());
    let Some(shell) = shells.find(|p| p.pane == pane && p.cwd == cwd) else {
        return Err(format!(
            "Overlord does not list pane {pane} as a shell in {cwd}; nothing was typed and the slot stays held"
        ).into());
    };
    record["pane"] = json!(pane);
    record["pid"] = json!(shell.pid);
    record["started"] = json!(shell.started);
    record["cwd"] = json!(shell.cwd);
    save(&record)?;
    // This dedicated pane should end with the worker even if its slot is released
    // before the next close pass. Replacing the shell also keeps its recorded PID.
    let line = format!(
        "exec '{}' worker enter {name}",
        ac.to_string().replace('\'', "'\\''")
    );
    if let Some(hold) = super::machines::network::before_start(&record)? {
        // The shell exists. Let the ordinary identity-checked close and release finish it.
        slot_files::write(token, files.join("exit"), "network hold")?;
        return Ok(Window::Held(hold));
    }
    if let Some(refusal) = overlord::keys(base, &pane, None, &request, &line)? {
        return Err(format!("The enter line was not typed: {refusal}").into());
    }
    Ok(Window::Started(record, files))
}
