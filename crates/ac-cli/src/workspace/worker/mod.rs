use super::{Result, client, credentials, delivery::overlord};
use crate::slots;
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

pub mod generated;
mod reclaim;
use reclaim::{base, conversation, held, named, repository, source};
mod pass;
use pass::pass;
pub(super) mod resume;
mod rotation;
pub mod rotation_generated;
pub(super) mod seat;
pub(super) mod seat_settings;
mod trust_alert;

const HELP: &str = "usage: ac worker start STORE ENDPOINT KEY NAME TASK [AGENT] TARGET
       ac worker pass STORE ENDPOINT KEY NAME
       ac worker enter NAME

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

const KEPT: [&str; 11] = [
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

fn begin(agent: &Value, tree: &Path, files: &Path) -> Result<ac_agents::Start> {
    if agent == "opencode" {
        let prompt = format!(
            "Read the file {} and do what it says.",
            files.join("prompt.txt").display()
        );
        return Ok(ac_agents::Start {
            cwd: tree.into(),
            argv: vec![
                "opencode".into(),
                "--auto".into(),
                "--prompt".into(),
                prompt.into(),
            ],
            env: &[],
        });
    }
    if agent == "muse" {
        let prompt = format!(
            "Read the file {} and do what it says.",
            files.join("prompt.txt").display()
        );
        return Ok(ac_agents::Start {
            cwd: tree.into(),
            argv: vec![
                "muse".into(),
                "--yolo".into(),
                "--workspace".into(),
                tree.as_os_str().into(),
                prompt.into(),
            ],
            env: &[],
        });
    }
    let agent = ac_agents::agent(agent.as_str().unwrap_or_default());
    let agent = agent.ok_or("AGENT is not a known agent")?;
    Ok(agent.interactive(tree, &files.join("prompt.txt")))
}

fn start(
    store: &Path,
    endpoint: &str,
    names: [&str; 5],
    automatic: bool,
    resume: Option<(&str, &str, Option<&str>)>,
) -> Result<Value> {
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
    source(&view, &json!(task))?;
    conversation(&view, &json!(task), name)?;
    let (selected, binding) = if requested.is_empty() {
        let (agent, bound) = rotation::select(&store, &base)?;
        (Some(agent), Some(bound))
    } else {
        (None, None)
    };
    let agent = selected.as_deref().unwrap_or(requested);
    if agent == "muse" {
        if !overlord::muse_available(&base).unwrap_or(false) {
            return Err("Refused: enable the Muse agent observation extension in overlord before starting a Muse worker; no slot was claimed".into());
        }
    } else if agent == "opencode" {
        if !overlord::opencode_available(&base).unwrap_or(false) {
            return Err("Refused: enable the OpenCode agent observation extension in overlord before starting an OpenCode worker; no slot was claimed".into());
        }
    } else {
        ac_agents::agent(agent).ok_or("AGENT is not a known agent")?;
    }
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
    // Ledger for the wasted count, just before the work is claimed and
    // before any window creation: a crash after this still counts a start,
    // while a refusal before it does not.
    seat::record_start(&store, name, task)?;
    let claim = slots::claim(&checkout, name, commit)?;
    let tree = fs::canonicalize(claim["tree"].as_str().unwrap_or_default())?;
    let files = tree.join(".worker");
    let _ = fs::remove_dir_all(&files);
    fs::create_dir(&files)?;
    fs::write(files.join(".gitignore"), "*\n")?;
    let (ac, key) = (
        std::env::current_exe()?,
        store.join(format!("credentials/{name}.key")),
    );
    let (ac, key, at, folder) = (ac.display(), key.display(), tree.display(), files.display());
    let mut prompt = format!(
        "You are worker session {name} of the workspace of the repository checked out at {at}, started for task {task}.\nCarry it out with the member skill, {at}/.agents/skills/member/SKILL.md, where AC is `{ac}`, ENDPOINT is `{endpoint}`, KEY is {key} and TASK is {task}.\nWait until the file {key} exists; it is your credential file. Write request files in {folder}.\n"
    );
    if let Some((report, _, Some(commit))) = resume {
        prompt.push_str(&format!("This checkout starts at checkpoint {commit} from {report}; read the task conversation and retain that work.\n"));
    }
    fs::write(files.join("prompt.txt"), prompt)?;
    let begun = begin(&json!(agent), &tree, &files)?;
    let cwd = begun.cwd.to_string_lossy();
    let request = format!("acw-{:x}", std::time::UNIX_EPOCH.elapsed()?.as_nanos());
    let mut record = json!({"task":task,"agent":agent,"request":request});
    if let Some((report, trigger, commit)) = resume {
        record["resume_report"] = json!(report);
        record["resume_trigger"] = json!(trigger);
        record["resume_commit"] = json!(commit);
    }
    if let Some(binding) = binding {
        record["account_binding"] = serde_json::to_value(binding)?;
    }
    let save = |record: &Value| fs::write(files.join("worker.json"), record.to_string());
    save(&record)?;
    let made = overlord::create(&base, &request, target, &cwd)
        .map_err(|error| format!("Window creation is uncertain; the slot stays held: {error}"))?;
    if made.is_err() {
        slots::release(claim["token"].as_str().unwrap_or_default(), false)?;
    }
    let pane = made.map_err(|no| format!("No window was created; the slot is released: {no}"))?;
    let listed = overlord::sessions(&base)?;
    let mut shells = listed
        .iter()
        .filter(|p| p.agent == "shell" && p.started.is_some());
    let Some(shell) = shells.find(|p| p.pane == pane && p.cwd == cwd) else {
        return Err(format!("Overlord does not list pane {pane} as a shell in {cwd}; nothing was typed and the slot stays held").into());
    };
    record["pane"] = json!(pane);
    record["pid"] = json!(shell.pid);
    record["started"] = json!(shell.started);
    record["cwd"] = json!(shell.cwd);
    save(&record)?;
    let line = format!("{ac} worker enter {name}");
    if let Some(refusal) = overlord::keys(&base, &pane, None, &request, &line)? {
        return Err(format!("The enter line was not typed: {refusal}").into());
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
    let start = begin(&record["agent"], &tree, &files)?;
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
    let mut command = std::process::Command::new(&start.argv[0]);
    command.args(&start.argv[1..]).env_clear();
    command.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(kept)));
    if let Some(binding) = binding {
        binding.apply(&mut command);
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
        ["start", store, endpoint, key, name, task, agent, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, agent, target],
            false,
            None,
        )?,
        ["start", store, endpoint, key, name, task, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, "", target],
            false,
            None,
        )?,
        ["pass", store, endpoint, key, name] => pass(Path::new(store), endpoint, key, name)?,
        ["enter", name] => return enter(name),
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
