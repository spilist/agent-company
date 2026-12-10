use super::{Result, client, credentials, delivery::overlord};
use crate::slots;
use generated::{Act, Facts};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub mod generated;
mod rotation;
pub mod rotation_generated;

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

fn held(name: &str) -> Result<(String, PathBuf, PathBuf, Value)> {
    let slots = slots::list()?;
    let mut all = slots["slots"].as_array().into_iter().flatten();
    let slot = all.find(|slot| slot["owner"] == name);
    let slot = slot.ok_or_else(|| format!("No work slot is held for worker {name}"))?;
    let tree = PathBuf::from(slot["tree"].as_str().unwrap_or_default());
    let files = tree.join(".worker");
    let record = serde_json::from_slice(&fs::read(files.join("worker.json"))?)?;
    let token = slot["token"].as_str().unwrap_or_default();
    Ok((token.into(), tree, files, record))
}

fn base() -> Result<String> {
    Ok(std::env::var("AC_OVERLORD")
        .map_err(|_| "Set AC_OVERLORD to the overlord daemon's address")?)
}

fn named<'a>(list: &'a Value, key: &str, id: &Value) -> Option<&'a Value> {
    list.as_array()?.iter().find(|item| item[key] == *id)
}

fn source(view: &Value, task: &Value) -> Result<Value> {
    let tasks = &view["journal"]["tasks"];
    let task = named(tasks, "id", task).ok_or("The workspace has no such task")?;
    let mission = named(&view["journal"]["missions"], "id", &task["mission"]);
    let revisions = mission.ok_or("The task has no mission")?["revisions"].as_array();
    let last = revisions.and_then(|revisions| revisions.last());
    Ok(last.ok_or("The mission has no revision")?["source"].clone())
}

/// The repository a task's worker starts in: the task's own, else its goal's, else the home one.
fn repository(view: &Value, task: &Value) -> Result<String> {
    let task =
        named(&view["journal"]["tasks"], "id", task).ok_or("The workspace has no such task")?;
    let mission = named(&view["journal"]["missions"], "id", &task["mission"]);
    let slug = |value: Option<&Value>| value.and_then(|v| v.as_str()).map(str::to_owned);
    Ok(super::repositories::generated::repository_of(
        &slug(task.get("repository")),
        &slug(mission.and_then(|m| m.get("repository"))),
    ))
}

/// The task's own conversation, refused while another session is working the task.
fn conversation<'a>(view: &'a Value, task: &Value, name: &str) -> Result<&'a Value> {
    let thread = named(&view["threads"], "id", task).ok_or("The task has no conversation")?;
    let phase = named(&view["journal"]["tasks"], "id", task).map(|task| &task["state"]["phase"]);
    let holder = &thread["session"];
    if phase == Some(&json!("running")) && *holder != json!(name) {
        return Err(format!(
            "Refused: session {holder} is working task {task}; nothing was taken from it"
        )
        .into());
    }
    Ok(thread)
}

fn begin(agent: &Value, tree: &Path, files: &Path) -> Result<ac_agents::Start> {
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

fn start(store: &Path, endpoint: &str, names: [&str; 5]) -> Result<Value> {
    let [by, name, task, requested, target] = names;
    crate::journal::store::validate_key(name)?;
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
    let claim = slots::claim(&checkout, name, "HEAD")?;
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
    let prompt = format!(
        "You are worker session {name} of the workspace of the repository checked out at {at}, started for task {task}.\nCarry it out with the member skill, {at}/.agents/skills/member/SKILL.md, where AC is `{ac}`, ENDPOINT is `{endpoint}`, KEY is {key} and TASK is {task}.\nWait until the file {key} exists; it is your credential file. Write request files in {folder}.\n"
    );
    fs::write(files.join("prompt.txt"), prompt)?;
    let begun = begin(&json!(agent), &tree, &files)?;
    let cwd = begun.cwd.to_string_lossy();
    let request = format!("acw-{:x}", std::time::UNIX_EPOCH.elapsed()?.as_nanos());
    let mut record = json!({"task":task,"agent":agent,"request":request});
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
            if let Ok(panes) = overlord::sessions(&base) {
                if let Some(p) = panes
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
                                trust_question(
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
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Ok(record)
}

// The same request is persisted before transmission so an uncertain send can be replayed.
fn trust_question(
    endpoint: &str,
    starter: &Path,
    name: &str,
    files: &Path,
    record: &Value,
    view: &Value,
) -> Result<()> {
    trust_question_impl(endpoint, starter, name, files, record, view, true)
}

fn trust_question_impl(
    endpoint: &str,
    starter: &Path,
    name: &str,
    files: &Path,
    record: &Value,
    view: &Value,
    rebase: bool,
) -> Result<()> {
    let start = record["request"]
        .as_str()
        .ok_or("Worker has no start identity")?;
    let identity = crate::storage::digest(start.as_bytes());
    let prefix = format!("trust-{}-", &identity[..24]);
    if view["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|question| {
            question["id"]
                .as_str()
                .is_some_and(|id| id.starts_with(&prefix))
        })
    {
        return Ok(());
    }
    let path = files.join("trust-question.json");
    let thread =
        named(&view["threads"], "id", &record["task"]).ok_or("The task has no conversation")?;
    let request: Value = if path.exists() {
        serde_json::from_slice(&fs::read(&path)?)?
    } else {
        let digest = crate::storage::digest(&serde_json::to_vec(&thread["basis"])?);
        let key = format!("{prefix}{}", &digest[..16]);
        let body = format!(
            "Worker {name} is stopped at the {} folder trust dialog on this machine. Commander consent is needed before ac may configure slot trust; if consent was already given, please have main check the configuration.",
            record["agent"].as_str().unwrap_or("CLI")
        );
        let request = json!({"key":key,"command":{"operation":"question","thread":record["task"],"basis":thread["basis"],"body":body,"options":[],"respondent":"commander","affects":[],"supersedes":null}});
        let mut temporary = tempfile::NamedTempFile::new_in(files)?;
        temporary.write_all(&serde_json::to_vec(&request)?)?;
        temporary.as_file().sync_all()?;
        match temporary.persist_noclobber(&path) {
            Ok(_) => {
                fs::File::open(files)?.sync_all()?;
                request
            }
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                serde_json::from_slice(&fs::read(&path)?)?
            }
            Err(error) => return Err(error.error.into()),
        }
    };
    match client::acting_call(endpoint, starter, None, "commands", Some(&request)) {
        Ok(_) => (),
        Err(error) => {
            // A 4xx is an authoritative refusal. Only discard a refused request after a fresh
            // read proves its basis changed; uncertain outcomes keep their exact key and body.
            if rebase && error.to_string().starts_with("Workspace request rejected:") {
                let fresh = client::json_call(endpoint, starter, "state", None)?;
                let current = named(&fresh["threads"], "id", &record["task"])
                    .ok_or("The task has no conversation")?;
                if current["basis"] != request["command"]["basis"] {
                    fs::remove_file(&path)?;
                    return trust_question_impl(
                        endpoint, starter, name, files, record, &fresh, false,
                    );
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

fn pass(store: &Path, endpoint: &str, starter: &str, name: &str) -> Result<Value> {
    let (token, tree, files, record) = held(name)?;
    let (base, admin) = (base()?, store.join("administration.key"));
    let starter = Path::new(starter);
    let mark = |file: &str| fs::read_to_string(files.join(file)).ok();
    let (status, marked) = (mark("status"), mark("exit").is_some());
    let child = mark("agent").filter(|_| status.is_none());
    let ours = |p: &&overlord::Pane| {
        let shell = json!(p.pid) == record["pid"] && json!(p.started) == record["started"];
        json!(p.pane) == record["pane"] && (shell || Some(p.pid.to_string()) == child)
    };
    let here = |p: &&overlord::Pane| ours(p) && json!(p.cwd) == record["cwd"];
    let panes = overlord::sessions(&base)?;
    let pane = panes.iter().find(ours);
    let agent = pane.filter(|p| p.agent != "shell" && !p.state_approx);
    let certain = agent.and_then(|p| p.session_id.as_deref());
    let asked = |p: &overlord::Pane| p.pending_questions > 0 || !p.task["finished_at"].is_u64();
    let view = client::json_call(endpoint, starter, "state", None)?;
    let grant = named(&view["grants"], "id", &json!(format!("{name}-grant")));
    let task = named(&view["journal"]["tasks"], "id", &record["task"]);
    let did =
        |list: &str, key: &str| task.is_some_and(|t| named(&t[list], key, &json!(name)).is_some());
    let facts = Facts {
        gone: pane.is_none(),
        matching: pane.as_ref().is_some_and(here),
        marked,
        registered: credentials::path(store, Some(name))?.exists() && grant.is_some(),
        certain: certain.is_some(),
        exited: status.is_some(),
        taken: did("sorties", "owner"),
        reported: did("reports", "actor"),
        rested: agent.is_some_and(|p| p.state == "idle" && !asked(p)),
        dirty: !slots::uncommitted(&tree)?.is_empty(),
    };
    let standing = generated::stand(&facts);
    let act = generated::standing_act(standing);
    let acting = fs::read_to_string(starter)?;
    let acting = acting.split_once(':').map(|(session, _)| session);
    let send = |by: &Path, key: &str, acting: Option<&str>, command: Value| {
        let request = json!({"key":format!("{name}-{key}"),"acting":acting,"command":command});
        let proof = acting.map(|_| starter);
        client::acting_call(endpoint, by, proof, "commands", Some(&request))
    };
    let apply = |key: &str, command: Value| send(&admin, key, acting, command);
    let return_threads = || -> Result<()> {
        for thread in view["threads"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|thread| thread["session"] == name)
        {
            let thread_id = thread["id"]
                .as_str()
                .ok_or("Conversation has no identity")?;
            let generation = thread["generation"]
                .as_u64()
                .ok_or("Conversation has no generation")?;
            let command = json!({"operation":"return_thread","thread":thread_id,"generation":generation,"session":name});
            let digest = crate::storage::digest(thread_id.as_bytes());
            send(
                starter,
                &format!("return-{}-{generation}", &digest[..16]),
                None,
                command,
            )?;
        }
        Ok(())
    };
    if generated::trust_alert(&facts, child.is_some(), true) {
        let agent = record["agent"].as_str().and_then(ac_agents::agent);
        let detected = record["pane"]
            .as_str()
            .and_then(|p| overlord::screen(&base, p).ok())
            .is_some_and(|screen| agent.is_some_and(|a| a.trust_prompt(&screen)));
        if generated::trust_alert(&facts, child.is_some(), detected) {
            trust_question(endpoint, starter, name, &files, &record, &view)?;
        }
    }
    let (id, mut typed) = (record["request"].as_str().unwrap_or_default(), Value::Null);
    match (act, record["pane"].as_str(), certain) {
        (Act::Register, _, Some(session)) => {
            let thread = conversation(&view, &record["task"], name)?;
            apply(
                "register",
                json!({"operation":"register","session":name,"engine":record["agent"],"provider_session":session,"label":name}),
            )?;
            let scope = json!({"kind":"target","key":format!("task:{}", record["task"].as_str().unwrap_or_default())});
            apply(
                "grant",
                json!({"operation":"grant","session":name,"scope":scope,"capabilities":["work"],"source":source(&view, &record["task"])?,"reason":"Started as a worker for this task"}),
            )?;
            if thread["session"] != json!(name) {
                let assign = json!({"operation":"assign","thread":thread["id"],"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":name,"reason":"Started as a worker for this task"});
                send(starter, "assign", None, assign)?;
            }
            credentials::key(store, Some(name))?;
        }
        (Act::Exit, Some(pane), _) => {
            let agent = record["agent"].as_str().unwrap_or_default();
            let exit = if agent == "muse" {
                "/exit"
            } else {
                ac_agents::agent(agent)
                    .ok_or("AGENT is not a known agent")?
                    .exit()
            };
            let session = named(&view["sessions"], "id", &json!(name));
            let session = session.and_then(|session| session["provider_session"].as_str());
            let refused = match (&status, session) {
                (None, Some(session)) => {
                    let refused =
                        overlord::keys(&base, pane, Some(session), &format!("{id}-exit"), exit)?;
                    typed = json!(refused.as_deref().unwrap_or(exit));
                    refused.is_some()
                }
                _ => status.is_none(),
            };
            if !refused {
                fs::write(files.join("exit"), "")?;
            }
        }
        (Act::Close, Some(pane), _) => {
            if !overlord::sessions(&base)?.iter().any(|p| here(&p)) {
                return Err("The pane changed; nothing was closed".into());
            }
            return_threads()?;
            overlord::close(&base, pane)?;
        }
        (Act::Release, ..) => {
            return_threads()?;
            if grant.is_some_and(|grant| grant["revoked_at"].is_null()) {
                apply(
                    "revoke",
                    json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"The worker session ended"}),
                )?;
            }
            let _ = fs::remove_file(credentials::path(store, Some(name))?);
            slots::release(&token, false)?;
            let _ = fs::remove_dir_all(&files);
        }
        _ => {}
    }
    Ok(
        json!({"task":record["task"],"pane":record["pane"],"entered":mark("entered").is_some(),"session":certain,"registered":facts.registered,"taken":facts.taken,"reported":facts.reported,"status":status,"typed":typed,"standing":standing,"act":act,"says":generated::standing_says(standing)}),
    )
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
        ["start", store, endpoint, key, name, task, agent, target] => {
            start(Path::new(store), endpoint, [key, name, task, agent, target])?
        }
        ["start", store, endpoint, key, name, task, target] => {
            start(Path::new(store), endpoint, [key, name, task, "", target])?
        }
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
