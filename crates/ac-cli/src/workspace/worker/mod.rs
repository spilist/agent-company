use super::{Result, client, credentials, delivery::overlord};
use crate::slots;
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

#[derive(Debug)]
pub(super) struct StartFailure {
    pub message: String,
}

impl StartFailure {
    fn pre(message: String) -> Self {
        Self { message }
    }

    fn held<E: std::fmt::Display>(error: E) -> Self {
        Self {
            message: error.to_string(),
        }
    }
}

impl std::fmt::Display for StartFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for StartFailure {}

impl From<String> for StartFailure {
    fn from(message: String) -> Self {
        Self::pre(message)
    }
}

impl From<&str> for StartFailure {
    fn from(message: &str) -> Self {
        Self::pre(message.to_owned())
    }
}

impl From<std::io::Error> for StartFailure {
    fn from(error: std::io::Error) -> Self {
        Self::pre(error.to_string())
    }
}

impl From<serde_json::Error> for StartFailure {
    fn from(error: serde_json::Error) -> Self {
        Self::pre(error.to_string())
    }
}

impl From<Box<dyn std::error::Error>> for StartFailure {
    fn from(error: Box<dyn std::error::Error>) -> Self {
        Self::pre(error.to_string())
    }
}

mod exit_summary;
mod fresh;
pub mod generated;
mod launch;
pub(crate) mod machines;
mod reclaim;
mod sweep;
use launch::{KEPT, begin};
pub(super) use reclaim::repository;
use reclaim::{base, conversation, held, named, source};
mod pass;
use pass::pass;
pub(super) mod resume;
mod rotation;
pub mod rotation_generated;
pub(super) mod seat;
mod seat_backoff;
pub(super) mod seat_settings;
mod seat_skip;
mod trust_alert;
mod usage;

const HELP: &str = "usage: ac worker start STORE ENDPOINT KEY NAME TASK [AGENT[:MODEL]] TARGET
       ac worker list
       ac worker pass STORE ENDPOINT KEY NAME
       ac worker enter NAME
       ac worker review PR HEAD
       ac worker screens MERGE
       ac worker land ENDPOINT KEY TASK PR routine|decision
       ac worker survey
       ac worker merged

screens builds a trusted local merge and its base in temporary checkouts and records
the paired photographs in .git/ac-screens/MERGE for land. See docs/Landing.md.
review reads the independent review on spilist/agent-company. land is a manual main-only
merge from the primary checkout, leaving .git/ac-landing-pending until installation.
merged checks that reservation and the exact push CI. See docs/Landing.md.

list reads local CLI logins and daemon capabilities without starting a worker or moving the cursor.
MODEL overrides AC_WORKER_MODEL_<CLI> (uppercase), then the CLI default. Automatic OpenCode
requires an opencode-go model.
start claims a work slot labelled NAME in the checkout of the repository TASK belongs to, as this
machine's repositories.json maps it, whatever the directory it runs in, records the start in the slot,
asks the overlord daemon at AC_OVERLORD for a window beside pane TARGET and types this program's
path with `worker enter NAME` there. pass prints where the session stands and does one thing:
registers NAME with the session id overlord reports, grants it work on TASK alone and assigns it
TASK's conversation, types the agent's exit text after its report, closes the pane, or revokes the
grant and releases a slot without uncommitted work. enter is the typed line: it runs AGENT once,
only in the recorded pane, with a terminal program's environment, and writes its exit status.
KEY is the credential file of the session that starts the worker: it reads the workspace and
assigns the conversation under that session's own name, which needs manage on TASK. STORE is the
workspace store whose administration key registers, grants and revokes, naming that session as
acting and proving it with KEY; ENDPOINT includes /agent-company.
Exit status: 0 success or waiting, 2 refused, unavailable or a standing a person should look at.
A start that made no window releases its slot; one that may have made a window keeps it.";

fn start(
    store: &Path,
    endpoint: &str,
    names: [&str; 5],
    automatic: bool,
    resume: Option<(&str, &str, Option<&str>)>,
) -> std::result::Result<Value, StartFailure> {
    let [by, name, task, requested, target] = names;
    crate::journal::store::validate_key(name)?;
    let _launch_lock = resume::launch_lock(store, task, automatic)?;
    if held(name).is_ok() {
        return Err(format!("Worker {name} already holds a slot; follow it with pass").into());
    }
    let (base, store) = (base()?, fs::canonicalize(store)?);
    let starter = fs::read_to_string(by)?;
    let starter = starter.split_once(':').map(|(session, _)| session);
    if starter.is_none_or(super::generated::reserved) {
        return Err("Refused: KEY is the credential file of the registered session that starts the worker, not the commander's or the administration's".into());
    }
    let view = client::json_call(endpoint, Path::new(by), "state", None)?;
    if named(&view["sessions"], "id", &json!(name)).is_some() {
        return Err(format!("Worker name {name} is already registered; choose a new name").into());
    }
    if automatic && resume.is_none() {
        let store_db = store.join("journal.sqlite3");
        let main = match crate::storage::read_database(&store_db) {
            Ok(db) => match crate::workspace::lifecycle::main_session(&db) {
                Ok(main) => main,
                Err(error) => {
                    return Err(StartFailure::pre(format!(
                        "Task {task} was not rechecked because the store could not be read ({error}); nothing was started, try again"
                    )));
                }
            },
            Err(error) => {
                return Err(StartFailure::pre(format!(
                    "Task {task} was not rechecked because the store could not be read ({error}); nothing was started, try again"
                )));
            }
        };
        if let Some(main) = main {
            let thread = view["threads"].as_array().and_then(|threads| {
                threads
                    .iter()
                    .find(|t| t["target"] == json!({"kind":"task","id":task}))
            });
            let routed = match thread.and_then(|t| t["session"].as_str()) {
                None => thread.is_some(),
                Some(session) => {
                    session == main
                        || view["sessions"]
                            .as_array()
                            .is_some_and(|sessions| !sessions.iter().any(|s| s["id"] == session))
                }
            };
            if !routed {
                return Err(StartFailure::pre(format!(
                    "Task {task} is routed to a live session; the seat loop will not start it"
                )));
            }
        }
    }
    source(&view, &json!(task))?;
    conversation(&view, &json!(task), name)?;
    let (requested, explicit) = requested
        .split_once(':')
        .map_or((requested, None), |(a, m)| (a, Some(m)));
    let (selected, binding, model) = if requested.is_empty() && explicit.is_none() {
        let (agent, bound, model) = rotation::select(&store, &base)?;
        (Some(agent), Some(bound), model)
    } else {
        let worker = ac_agents::worker::worker(requested).ok_or("AGENT is not a known agent")?;
        let model = launch::model(worker, explicit, false)?;
        if ac_agents::agent(requested).is_none()
            && !overlord::capabilities(&base).is_ok_and(|caps| overlord::observes(&caps, worker))
        {
            return Err(format!("Refused: this Overlord needs an enabled built-in {requested} observer; no slot was claimed").into());
        }
        (None, None, model)
    };
    let agent = selected.as_deref().unwrap_or(requested);
    let slug = repository(&view, &json!(task))?;
    let checkout = super::repositories::checkout(&slug).ok_or_else(|| {
        format!(
            "This machine has no checkout for repository {slug}; map it in {}",
            super::repositories::host_file()
                .map_or("AC_REPOSITORIES".into(), |f| f.display().to_string())
        )
    })?;
    let commit = resume.and_then(|(_, _, commit)| commit).unwrap_or("HEAD");
    if commit != "HEAD"
        && !((commit.len() == 40 || commit.len() == 64)
            && commit.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err("A repair must name the exact reported commit object".into());
    }
    let is_seat = automatic && resume.is_none();
    if is_seat {
        seat::record_start(&store, name, task)?;
    }
    let claim = match slots::claim(&checkout, name, commit) {
        Ok(claim) => claim,
        Err(error) => {
            if is_seat {
                seat::forget_requested(&store, name);
            }
            return Err(StartFailure::from(error.to_string()));
        }
    };
    let tree =
        fs::canonicalize(claim["tree"].as_str().unwrap_or_default()).map_err(StartFailure::held)?;
    let files = tree.join(".worker");
    let _ = fs::remove_dir_all(&files);
    fs::create_dir(&files).map_err(StartFailure::held)?;
    fs::write(files.join(".gitignore"), "*\n").map_err(StartFailure::held)?;
    let (ac, key) = (
        std::env::current_exe().map_err(StartFailure::held)?,
        store.join(format!("credentials/{name}.key")),
    );
    let (ac, key, at, folder) = (ac.display(), key.display(), tree.display(), files.display());
    let mut prompt = format!(
        "You are worker session {name} of the workspace of the repository checked out at {at}, started for task {task}.\nCarry it out with the member skill, {at}/.agents/skills/member/SKILL.md, where AC is `{ac}`, ENDPOINT is `{endpoint}`, KEY is {key} and TASK is {task}.\nWait until the file {key} exists; it is your credential file. Write request files in {folder}.\n"
    );
    if slug == "ac" && super::landing::serial::enabled() {
        prompt.push_str("Use the automatic queue handoff in docs/Landing.md. Keep a clean local worker branch. Skip worker push, PR and external review. For public repository work only, after verification and publication checks include the ac:queue evidence row. The queue owns publication, review and installation. Omit this row when publication is forbidden.\n");
    } else if slug == "ac" {
        prompt.push_str("Unless the task forbids publication, you are authorized and expected to push your own worker branch to spilist/agent-company, open its PR, and answer its review there. Follow docs/Landing.md and report the PR, Reviewed head, Blocker count and answers. Only main merges and installs.\n");
    }
    if let Some((report, _, Some(commit))) = resume {
        prompt.push_str(&format!("This checkout starts at checkpoint {commit} from {report}; read the task conversation and retain that work.\n"));
    }
    if let Some(t) = named(&view["journal"]["tasks"], "id", &json!(task))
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
    fs::write(files.join("prompt.txt"), prompt).map_err(StartFailure::held)?;
    let request = format!(
        "acw-{:x}",
        std::time::UNIX_EPOCH
            .elapsed()
            .map_err(StartFailure::held)?
            .as_nanos()
    );
    let mut record = json!({"task":task,"agent":agent,"request":request});
    if let Some((report, trigger, commit)) = resume {
        record["resume_report"] = json!(report);
        record["resume_trigger"] = json!(trigger);
        record["resume_commit"] = json!(commit);
    }
    if let Some(binding) = binding {
        record["account_binding"] = serde_json::to_value(binding).map_err(StartFailure::held)?;
    }
    if let Some(model) = model {
        record["model"] = json!(model);
    }
    let (begun, _) = begin(&record, &tree, &files).map_err(StartFailure::held)?;
    let cwd = begun.cwd.to_string_lossy();
    let save = |record: &Value| fs::write(files.join("worker.json"), record.to_string());
    save(&record).map_err(StartFailure::held)?;
    let pane = match overlord::create(&base, &request, target, &cwd) {
        Ok(pane) => pane,
        Err(overlord::CreateError::Down(error)) => {
            slots::release(claim["token"].as_str().unwrap_or_default(), false)
                .map_err(StartFailure::held)?;
            if is_seat {
                seat::forget_requested(&store, name);
            }
            return Err(StartFailure {
                message: format!("No window was created; the slot is released: {error}"),
            });
        }
        Err(overlord::CreateError::Refused(error)) => {
            slots::release(claim["token"].as_str().unwrap_or_default(), false)
                .map_err(StartFailure::held)?;
            if is_seat {
                seat::forget_requested(&store, name);
            }
            return Err(StartFailure {
                message: format!("No window was created; the slot is released: {error}"),
            });
        }
        Err(overlord::CreateError::Uncertain(error)) => {
            return Err(StartFailure {
                message: format!("Window creation is uncertain; the slot stays held: {error}"),
            });
        }
    };
    let listed = overlord::sessions(&base).map_err(StartFailure::held)?;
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
    if is_seat && let Err(error) = seat::confirm_start(&store, name) {
        if resume::held()
            .map(|held| held.iter().all(|(owner, _)| owner != name))
            .unwrap_or(false)
        {
            seat::forget_requested(&store, name);
        }
        return Err(StartFailure::held(error));
    }
    let line = format!("{ac} worker enter {name}");
    if let Some(refusal) =
        overlord::keys(&base, &pane, None, &request, &line).map_err(StartFailure::held)?
    {
        return Err(StartFailure::held(format!(
            "The enter line was not typed: {refusal}"
        )));
    }
    // Watch the bounded startup interval as well as later passes. A slow launch remains unknown
    // and is checked again by pass; never infer a dialog from a missing session.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while std::time::Instant::now() < until {
        if let Ok(child) = fs::read_to_string(files.join("agent")) {
            if files.join("status").exists() {
                break;
            }
            if let Ok(panes) = overlord::sessions(&base)
                && let Some(p) = panes
                    .iter()
                    .find(|p| p.pane == pane && p.pid.to_string() == child && p.cwd == cwd)
            {
                if !p.state_approx && p.session_id.is_some() {
                    break;
                }
                let detected = overlord::screen(&base, &pane).ok().is_some_and(|screen| {
                    ac_agents::agent(agent).is_some_and(|a| a.trust_prompt(&screen))
                });
                if detected {
                    let published = client::json_call(endpoint, Path::new(by), "state", None)
                        .and_then(|fresh| {
                            trust_alert::trust_question(
                                endpoint,
                                Path::new(by),
                                name,
                                &files,
                                &record,
                                &fresh,
                            )
                        });
                    if let Err(error) = published {
                        record["trust_notice"] = json!(format!(
                            "Trust dialog detected; publishing the commander question failed: {error}. Run worker pass to retry."
                        ));
                    } else {
                        record["trust_notice"] =
                            json!("Trust dialog detected; commander question recorded.");
                    }
                    break;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Ok(record)
}

fn enter(name: &str) -> Result<()> {
    let (_, tree, files, record) = held(name)?;
    if std::env::var("TMUX_PANE").ok().map(Value::from) != Some(record["pane"].clone()) {
        return Err(format!("Refused: this is not the pane recorded for worker {name}").into());
    }
    let (start, opencode_config) = begin(&record, &tree, &files)?;
    std::env::set_current_dir(&start.cwd)?;
    let binding: Option<ac_agents::account::Binding> = if record["account_binding"].is_null() {
        None
    } else {
        let binding: ac_agents::account::Binding =
            serde_json::from_value(record["account_binding"].clone())?;
        if let Err(error) = binding.verify() {
            fs::write(files.join("status"), format!("not started: {error}"))?;
            return Err(error);
        }
        Some(binding)
    };
    let mut mark = fs::File::create_new(files.join("entered"))
        .map_err(|error| format!("Refused: worker {name} was entered before ({error})"))?;
    write!(mark, "{}", std::process::id())?;
    let kept =
        |name: &str| KEPT.contains(&name) || name.starts_with("LC_") || start.env.contains(&name);
    let mut command = match &binding {
        Some(b) => b.command(record["agent"].as_str().unwrap_or_default())?,
        None => std::process::Command::new(&start.argv[0]),
    };
    command.current_dir(&start.cwd);
    command.args(&start.argv[1..]).env_clear();
    command.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(kept)));
    if let Some(binding) = binding {
        binding.apply(&mut command);
    }
    if let Some(config) = opencode_config {
        command.env("OPENCODE_CONFIG_CONTENT", config);
    }
    let status = match command.spawn() {
        Ok(mut child) => {
            fs::write(files.join("agent"), child.id().to_string())?;
            let code = child.wait()?.code();
            code.map_or("signal".into(), |code| code.to_string())
        }
        Err(error) => format!("not started: {error}"),
    };
    Ok(fs::write(files.join("status"), status)?)
}

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let standing = match args.as_slice() {
        ["list"] => rotation::inventory(),
        ["start", store, endpoint, key, name, task, agent, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, agent, target],
            false,
            None,
        )
        .map_err(|failure| failure.message)?,
        ["start", store, endpoint, key, name, task, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, "", target],
            false,
            None,
        )
        .map_err(|failure| failure.message)?,
        ["pass", store, endpoint, key, name] => pass(Path::new(store), endpoint, key, name)?,
        ["enter", name] => return enter(name),
        ["review", pr, head] => super::landing::manual::review(pr.parse()?, head)?,
        ["screens", merge] => super::landing::screens::capture(merge)?,
        ["land", endpoint, key, task, pr, mode] => {
            super::landing::manual::land(endpoint, Path::new(key), task, pr.parse()?, mode)?
        }
        ["survey"] => serde_json::to_value(machines::survey(&base()?)?.0)?,
        ["merged"] => super::landing::manual::merged()?,
        ["--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        _ => return Err(HELP.into()),
    };
    println!("{}", serde_json::to_string_pretty(&standing)?);
    match standing["act"] == "look" {
        true => Err(standing["says"].as_str().unwrap_or_default().into()),
        false => Ok(()),
    }
}
