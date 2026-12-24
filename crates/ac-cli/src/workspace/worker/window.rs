//! The part of a start that needs no workspace authority: a slot, the prompt, a window and the
//! typed enter line. A local start and a peer start both use it.
use super::{Result, StartFailure, launch::begin, named, seat};
use crate::{slots, workspace::delivery::overlord};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

const CONTROL: &str = ".ac";

/// The path survives slot reuse. A delayed reply must still belong to this claim.
pub(super) fn write(token: &str, path: PathBuf, value: impl AsRef<[u8]>) -> Result<()> {
    Ok(slots::with_claim(token, |_| fs::write(path, value))??)
}

pub(super) fn markers(token: &str, files: &Path) -> Result<(Option<String>, bool, Option<String>)> {
    let status = exit_status(files);
    let marked = fs::read_to_string(files.join("exit")).is_ok();
    let child = fs::read_to_string(files.join("agent"))
        .ok()
        .filter(|_| status.is_none());
    // Validate after the reads, including held's worker record, without locking over I/O.
    slots::with_claim(token, |_| (status, marked, child))
}

// Older workers wrote exit records next to their own evidence. Only accept the
// three forms written by enter, so an unrelated file cannot hide a live child.
pub(super) fn exit_status(files: &Path) -> Option<String> {
    fs::read_to_string(files.join("status")).ok().filter(|s| {
        s.parse::<i32>().is_ok_and(|code| code.to_string() == *s)
            || s == "signal"
            || s.starts_with("not started: ")
    })
}

/// Launch adapters use the canonical checkout or its parent. Both belong to the slot.
pub(super) fn launch_dir(tree: &Path, cwd: &str) -> bool {
    let dir = Path::new(cwd);
    dir == tree || tree.parent() == Some(dir)
}

/// A worker already running during upgrade keeps its original control directory.
pub(super) fn control(tree: &Path) -> std::io::Result<PathBuf> {
    let work = tree.join(".worker");
    let private = work.join(CONTROL);
    if private.is_dir() && private.join("worker.json").try_exists()? {
        Ok(private)
    } else {
        Ok(work)
    }
}

/// The lines after the fixed head of a worker prompt, read from the workspace on the controller.
pub(super) fn prompt_tail(view: &Value, task: &str, slug: &str) -> String {
    let mut prompt = String::new();
    if slug == "ac" {
        prompt.push_str("Carry it out with the member skill, .agents/skills/member/SKILL.md in this checkout, which owns the order of the work above here.\n");
        prompt.push_str(match view["seat"]["automatic_queue"].as_bool() {
            Some(true) => "Use the automatic queue handoff in docs/Landing.md for verified public repository work with permission to publish. Keep a clean local worker branch. Only then push the handoff branch your take receipt names with `git push origin HEAD:refs/heads/<handoff>` and report exactly one extra ac:queue evidence row with decision or routine. The queue owns PRs, review and installation. For private, publication-forbidden, manual, unfinished or uncertain work, report instead one ac:outside-queue evidence row whose observation says why. A passing report with a commit and neither row is refused; never publish to clear that. Check result.handoff in the receipt before finishing.\n",
            Some(false) => "For authorized public work, push your own worker branch (the handoff named in your take receipt) to spilist/agent-company, open its PR, and answer its review there. Follow docs/Landing.md and report the PR, Reviewed head, Blocker count and answers. Only main merges and installs.\n",
            None => "The controller's publication route is unknown. Keep the commit local and report with one ac:outside-queue evidence row explaining the missing route. Ask main to confirm the route before publication. Follow an explicit queue handoff direction from main for this task only for authorized public work.\n",
        });
    } else {
        prompt.push_str("Commit on the handoff branch your take receipt names, push that branch to origin so another machine can fetch and continue it, and report its full commit.\n");
    }
    let known = named(&view["journal"]["tasks"], "id", &json!(task));
    if let Some(commit) = known.and_then(|t| t["continues"].as_str()) {
        prompt.push_str(&crate::workspace::report_commit::continue_from(commit));
        prompt.push('\n');
    }
    if let Some(t) = known
        && let Some(a) = t["assessments"]
            .as_array()
            .and_then(|v| v.last().filter(|x| x["verdict"] == json!("reject")))
    {
        // Marker mirrors verdict_delivery from the same stored basis.
        let revisions = t["revisions"].as_array();
        let current = revisions.and_then(|revisions| revisions.last());
        let basis_revision = a["basis"]["revision"].as_u64();
        let older = match (
            revisions.and_then(|revisions| {
                revisions
                    .iter()
                    .find(|revision| revision["revision"].as_u64() == basis_revision)
            }),
            current,
        ) {
            (Some(old), Some(current)) => {
                old["requirements"] != current["requirements"]
                    || old["consumer"] != current["consumer"]
            }
            _ => true,
        };
        let marker = if older {
            " This verdict is for an older revision of the requirements."
        } else {
            ""
        };
        prompt.push_str(&format!(
            "Previous verdict on {task}: reject from {} — {}.{marker} Read it before planning.\n",
            a["report"].as_str().unwrap_or(""),
            a["summary"].as_str().unwrap_or("")
        ));
    }
    prompt
}

pub(super) enum Window {
    Started(Value, PathBuf),
    Held(Value),
}

/// Claims a slot labelled NAME, writes the prompt and record, asks overlord for a window beside
/// TARGET and types the enter line. With `seat`, keeps that store's start ledger in step.
pub(super) struct WindowStart<'a> {
    pub name: &'a str,
    pub task: &'a str,
    pub endpoint: &'a str,
    pub target: &'a str,
    pub base: &'a str,
    pub checkout: &'a Path,
    pub key: &'a Path,
    pub tail: &'a str,
    pub seat: Option<&'a Path>,
    pub store: Option<&'a Path>,
}

pub(super) fn window(
    s: WindowStart<'_>,
    mut record: Value,
    admitted: &super::admission::Admitted,
) -> std::result::Result<Window, StartFailure> {
    let (name, task, endpoint, target, base, checkout, key, tail, seat, store) = (
        s.name, s.task, s.endpoint, s.target, s.base, s.checkout, s.key, s.tail, s.seat, s.store,
    );
    record["agent"] = json!(admitted.cli());
    if let Some(store) = store {
        record["store"] = json!(store);
    }
    let forget = || {
        if let Some(store) = seat {
            seat::forget_requested(store, name);
        }
    };
    let claim = match slots::claim(checkout, name, "HEAD") {
        Ok(claim) => claim,
        Err(error) => {
            forget();
            return Err(StartFailure::from(error.to_string()));
        }
    };
    let token = claim["token"].as_str().unwrap_or_default();
    let tree =
        fs::canonicalize(claim["tree"].as_str().unwrap_or_default()).map_err(StartFailure::held)?;
    let files = tree.join(".worker");
    fs::create_dir(&files).map_err(StartFailure::held)?;
    fs::write(files.join(".gitignore"), "*\n").map_err(StartFailure::held)?;
    let ac = std::env::current_exe().map_err(StartFailure::held)?;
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
`AC workspace task ENDPOINT KEY TASK` is the consistent workspace snapshot narrowed to TASK, its source conversations and the main's instructions for this reader. It holds TASK in journal.tasks, the numbered requirements of its last revision being the conditions, and its conversation in threads under target {{\"kind\":\"task\",\"id\":TASK}}. `AC workspace show ENDPOINT KEY` still returns the whole workspace. `AC workspace describe take comment report wait acknowledge` gives each request, sent as a file with `AC workspace apply ENDPOINT KEY FILE`.
After taking TASK and again immediately before reporting, refresh task. For every TASK thread with session {name}, read the full body of each incoming comment (match comments.thread to threads.id), inspect attachments and apply corrections. With your own KEY, acknowledge each incoming message you read using thread, comment (its id) and digest (amended.digest if present, otherwise source.snapshot) from that reading. A task read retries a timed-out or unreadable response once and records both attempts in its read field when only the retry succeeds. Use a fresh request key per version. On a missing read or further edit, repeat this check and update your evidence before retrying.
Take TASK, comment your plan on its conversation, do the work, then report one evidence entry per condition, the commit if you made one and the check you ran as gate. Raise an act that cannot be undone on the conversation instead of doing it.
After you take TASK there is no time or turn limit: keep working through as many tool calls as it takes until you have sent the report or a wait, and a large task is never a reason to stop. A long design, a slow check or a big diff is not a block: run slow checks as background tasks and wait on their handle, commit partial work and say progress with a comment. A plan, a progress note or a final message without a report or a wait is a failure, not an ending.
Send wait only for a concrete dependency you cannot resolve yourself, naming who can unblock it (including main) and the observable evidence that permits resuming. You cannot take a wait back and only main reassigns the task, so size, time or doubt about finishing is never a reason to send one.
Only the wait for the credential file is bounded: two minutes, then say so in the terminal and stop. End your turn only after the report or the wait.
You may use subagents for independent parts and for read-only review that does not replace the main's or commander's review; you decide when to split. If one cannot start or fails, say so on the conversation rather than hiding it.
"
    );
    prompt.push_str(tail);
    let files = files.join(CONTROL);
    fs::create_dir(&files).map_err(StartFailure::held)?;
    fs::write(files.join("prompt.txt"), prompt).map_err(StartFailure::held)?;
    let request = format!(
        "acw-{:x}",
        std::time::UNIX_EPOCH
            .elapsed()
            .map_err(StartFailure::held)?
            .as_nanos()
    );
    record["request"] = json!(request);
    if record["agent"] == "pi" {
        record["pi_concurrency"] = json!(
            super::launch::pi_concurrency()
                .map_err(StartFailure::from)?
                .unwrap_or_else(|| "1".into())
        );
    }
    record["quota_base"] = json!(base);
    let (begun, _) = begin(&record, &tree, &files).map_err(StartFailure::held)?;
    let cwd = begun.cwd.to_string_lossy();
    let save = |record: &Value| {
        let saved = write(token, files.join("worker.json"), record.to_string());
        slots::moved();
        saved
    };
    let release_slot = || slots::release(token, false).map_err(StartFailure::held);
    save(&record).map_err(StartFailure::held)?;
    let release = |error: String| {
        release_slot()?;
        forget();
        Err(StartFailure::every_task(format!(
            "No window was created; the slot is released: {error}"
        )))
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
            return Err(StartFailure::pre(format!(
                "Window creation is uncertain; the slot stays held: {error}"
            )));
        }
    };
    let listed = overlord::sessions(base).map_err(StartFailure::held)?;
    let mut shells = listed
        .iter()
        .filter(|p| p.agent == "shell" && p.started.is_some());
    let Some(shell) = shells.find(|p| p.pane == pane && p.cwd == cwd) else {
        return Err(StartFailure::held(format!(
            "Overlord does not list pane {pane} as a shell in {cwd}; nothing was typed and the slot stays held"
        )));
    };
    record["pane"] = json!(pane);
    record["pid"] = json!(shell.pid);
    record["started"] = json!(shell.started);
    record["cwd"] = json!(shell.cwd);
    save(&record).map_err(StartFailure::held)?;
    if let Some(store) = seat
        && let Err(error) = seat::confirm_start(store, name)
    {
        if super::resume::held()
            .map(|held| held.iter().all(|(owner, _)| owner != name))
            .unwrap_or(false)
        {
            seat::forget_requested(store, name);
        }
        return Err(StartFailure::held(error));
    }
    // This dedicated pane should end with the worker even if its slot is released
    // before the next close pass. Replacing the shell also keeps its recorded PID.
    let line = format!(
        "exec '{}' worker enter {name}",
        ac.to_string().replace('\'', "'\\''")
    );
    if let Some(hold) = super::machines::network::before_start(&record)? {
        // The shell exists. Let the ordinary identity-checked close and release finish it.
        write(token, files.join("exit"), "network hold").map_err(StartFailure::held)?;
        return Ok(Window::Held(hold));
    }
    if let Some(refusal) =
        overlord::keys(base, &pane, None, &request, &line).map_err(StartFailure::held)?
    {
        return Err(StartFailure::held(format!(
            "The enter line was not typed: {refusal}"
        )));
    }
    Ok(Window::Started(record, files))
}

#[test]
fn publication_route_comes_only_from_the_controller() {
    let ac = |seat| prompt_tail(&json!({"seat":seat}), "task", "ac");
    for seat in [
        json!({}),
        json!({"automatic_queue":null}),
        json!({"automatic_queue":"false"}),
    ] {
        let prompt = ac(seat);
        assert!(!prompt.contains("open its PR"), "{prompt}");
        assert!(!prompt.contains("git push"));
        assert!(prompt.contains("ac:outside-queue"));
        assert!(prompt.contains("main to confirm"));
    }
    let queued = ac(json!({"automatic_queue":true}));
    assert!(queued.contains("automatic queue handoff"));
    assert!(!queued.contains("open its PR"));
    let manual = ac(json!({"automatic_queue":false}));
    assert!(manual.contains("open its PR"));
    assert!(!manual.contains("automatic queue handoff"));
    let other = json!({"seat":{"automatic_queue":true},
        "journal":{"tasks":[{"id":"task","continues":"c1"}]}});
    let other = prompt_tail(&other, "task", "other");
    assert!(other.contains("Continue from c1: git fetch"));
    assert!(other.contains("another machine"));
    assert!(!other.contains("ac:queue"));
}
