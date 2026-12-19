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
mod free_check;
mod fresh;
pub mod generated;
pub(super) mod holdings;
mod launch;
mod limit_peer;
mod limit_recovery;
mod lost_restart;
mod lost_seat;
pub(crate) mod machines;
pub(super) mod outcome;
mod reclaim;
mod shortcut;
mod sweep;
use launch::{KEPT, begin};
pub(super) use reclaim::repository;
use reclaim::{base, conversation, held, named, source};
mod pass;
use pass::pass;
pub(super) mod resume;
mod resume_unreachable;
mod rotation;
pub mod rotation_generated;
pub(super) mod seat;
mod seat_backoff;
mod seat_idle;
pub(crate) mod seat_policy;
pub(super) mod seat_settings;
mod seat_skip;
mod trust_alert;
pub(super) mod usage;
mod window;
use window::{prompt_tail, window};

mod help;
use help::HELP;

fn start(
    store: &Path,
    endpoint: &str,
    names: [&str; 5],
    automatic: bool,
    resume: Option<(&str, &str, Option<&str>)>,
    ignore_holders: &[String],
) -> std::result::Result<Value, StartFailure> {
    let [by, name, task, requested, target] = names;
    crate::journal::store::validate_key(name)?;
    let _launch_lock = if ignore_holders.is_empty() {
        resume::launch_lock(store, task, automatic)?
    } else {
        resume::launch_lock_except(store, task, automatic, ignore_holders)?
    };
    if machines::pull::policy(store)?.tasks.contains_key(task) {
        return Err(format!("Task {task} is reserved for peer pickup in worker-pull.json").into());
    }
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
    let (selected, model) = if requested.is_empty() && explicit.is_none() {
        (Some(rotation::select(&store, &base)?), None)
    } else {
        let worker = ac_agents::worker::worker(requested).ok_or("AGENT is not a known agent")?;
        let model = launch::model(worker, explicit)?;
        if ac_agents::agent(requested).is_none()
            && !overlord::capabilities(&base).is_ok_and(|caps| overlord::observes(&caps, worker))
        {
            return Err(format!("Refused: this Overlord needs an enabled built-in {requested} observer; no slot was claimed").into());
        }
        (None, model)
    };
    let named = match &selected {
        None if ac_agents::account::start_binds_its_login(requested)? => {
            Some(rotation::named_binding(requested)?)
        }
        _ => None,
    };
    let agent = selected.as_ref().map_or(requested, |s| s.agent.as_str());
    let delivery = overlord::capabilities(&base)
        .ok()
        .and_then(|caps| overlord::delivers(&caps, agent));
    let supported = ac_agents::worker::worker(agent).is_none_or(|worker| {
        worker.delivery_supported(
            selected.as_ref().map(|s| s.binding.opencode_db()),
            model.as_deref(),
        )
    });
    if delivery == Some(false) || (delivery == Some(true) && !supported) {
        eprintln!(
            "Warning: {agent} cannot receive ac messages in this start mode; main sees delivery:false and automatic repair may replace it"
        );
    }
    let slug = repository(&view, &json!(task))?;
    if resume.is_none()
        && slug == "ac"
        && seat::landing_full(
            &crate::storage::read_database(&store.join("journal.sqlite3"))
                .map_err(|e| e.to_string())?,
        )?
    {
        return Err("Landing backlog has priority for this repository".into());
    }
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
    super::landing::share::ensure_commit(&checkout, commit)?;
    let is_seat = automatic && resume.is_none();
    if is_seat {
        seat::record_start(&store, name, task)?;
    }
    let mut record = json!({"task":task,"agent":agent,"seat_start":is_seat});
    if let Some((report, trigger, commit)) = resume {
        record["resume_report"] = json!(report);
        record["resume_trigger"] = json!(trigger);
        record["resume_commit"] = json!(commit);
    }
    if let Some(selected) = &selected {
        record["account_binding"] = serde_json::to_value(&selected.binding)?;
        selected.record(&mut record);
    }
    if let Some(binding) = &named {
        record["account_binding"] = serde_json::to_value(binding)?;
    }
    if let Some(model) = model {
        record["model"] = json!(model);
    }
    let checkpoint = resume.and_then(|(report, _, commit)| commit.map(|c| (report, c)));
    let tail = prompt_tail(&view, task, &slug, checkpoint);
    let seat = is_seat.then_some(store.as_path());
    let key = store.join(format!("credentials/{name}.key"));
    let window::Window::Started(mut record, files) = window(
        [name, task, endpoint, target],
        &base,
        (&checkout, commit),
        &key,
        &tail,
        record,
        seat,
    )?
    else {
        return Err("Unexpected network hold for local worker".into());
    };
    let pane = record["pane"].as_str().unwrap_or_default().to_owned();
    let cwd = record["cwd"].as_str().unwrap_or_default().to_owned();
    // Watch the bounded startup interval as well as later passes. A slow launch remains unknown
    // and is checked again by pass; never infer a dialog from a missing session.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while std::time::Instant::now() < until {
        if let Ok(child) = fs::read_to_string(files.join("agent")) {
            if exit_status(&files).is_some() {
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
    let (token, tree, files, mut record) = held(name)?;
    // Older workers may have recorded a shared-home 429 from another login.
    // It cannot justify a paid-first start, including a legacy --model argument.
    record["free_exhausted"] = Value::Null;
    let write = |file: &str, value: String| window::write(&token, files.join(file), value);
    if std::env::var("TMUX_PANE").ok().map(Value::from) != Some(record["pane"].clone()) {
        return Err(format!("Refused: this is not the pane recorded for worker {name}").into());
    }
    let (start, pair) = match begin(&record, &tree, &files) {
        Ok(begun) => begun,
        Err(error) => {
            write("status", format!("not started: {error}"))?;
            return Err(error);
        }
    };
    // Keep the parent's slot root stable even when AC_SLOTS is relative.
    let snapshot = launch::entry_quotas(&record);
    let mut provider_key = None;
    let binding: Option<ac_agents::account::Binding> = if record["account_binding"].is_null() {
        None
    } else {
        let binding: ac_agents::account::Binding =
            serde_json::from_value(record["account_binding"].clone())?;
        match binding.verified_provider_key(rotation::PROVIDER_KEYS) {
            Ok(read) => provider_key = read,
            Err(error) => {
                write("status", format!("not started: {error}"))?;
                return Err(error);
            }
        }
        Some(binding)
    };
    let mut entry_config = None;
    if let (Some(binding), Some(pair)) = (&binding, &pair) {
        let fallback =
            pair.entry_fallback(binding, record["go_fallback"] == true, snapshot.as_ref());
        let go_first = rotation_generated::go_first(record["free_exhausted"] == true, fallback);
        if record["free_exhausted"] == true && !fallback {
            let error = "Free quota was exhausted today and Go was not verified at entry";
            write("status", format!("not started: {error}"))?;
            return Err(error.into());
        }
        entry_config = Some(if go_first {
            pair.go_config()
        } else {
            pair.entry_config(binding, record["go_fallback"] == true, snapshot.as_ref())
        });
    }
    let mut mark = slots::with_claim(&token, |_| fs::File::create_new(files.join("entered")))?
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
    let mut entry_go = None;
    if let Some((variable, value)) = provider_key {
        command.env(variable, value);
    }
    if let Some(binding) = binding {
        binding.apply(&mut command);
        if let Some(config) = entry_config {
            let fallback = config["enabled_providers"]
                .as_array()
                .is_some_and(|providers| providers.iter().any(|p| p == "opencode-go"));
            command.env("OPENCODE_CONFIG_CONTENT", config.to_string());
            entry_go = Some(fallback);
        }
    }
    if let Some(fallback) = entry_go {
        record["entry_go_fallback"] = json!(fallback);
        write("worker.json", record.to_string())?;
    }
    if let Some(hold) = machines::network::before_start(&record)? {
        write("exit", hold.to_string())?;
        return Err(format!("Worker not started: {hold}").into());
    }
    let status = match command.spawn() {
        Ok(mut child) => {
            if let Err(error) = write("agent", child.id().to_string()) {
                // A child without its PID record cannot be followed by the starter.
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
            let code = child.wait()?.code();
            code.map_or("signal".into(), |code| code.to_string())
        }
        Err(error) => format!("not started: {error}"),
    };
    write("status", status)
}

// Older workers wrote exit records next to their own evidence. Only accept the
// three forms written by enter, so an unrelated file cannot hide a live child.
fn exit_status(files: &Path) -> Option<String> {
    fs::read_to_string(files.join("status")).ok().filter(|s| {
        s.parse::<i32>().is_ok_and(|code| code.to_string() == *s)
            || s == "signal"
            || s.starts_with("not started: ")
    })
}

pub fn check(args: &[String]) -> Option<Result<bool>> {
    let [command, store, flag] = args else {
        return None;
    };
    (command == "integrations" && flag == "--check")
        .then(|| super::landing::retire::check(Path::new(store)))
}

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let standing = match args.as_slice() {
        ["list"] => rotation::inventory(),
        ["shortcut", host, cwd, session, intent @ ("queue" | "steer")] => {
            shortcut::run(host, cwd, session, intent)?
        }
        ["start", store, endpoint, key, name, task, agent, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, agent, target],
            false,
            None,
            &[],
        )
        .map_err(|failure| failure.message)?,
        ["start", store, endpoint, key, name, task, target] => start(
            Path::new(store),
            endpoint,
            [key, name, task, "", target],
            false,
            None,
            &[],
        )
        .map_err(|failure| failure.message)?,
        ["pass", store, endpoint, key, name] => {
            sweep::sweep_ended(endpoint, Path::new(key), Path::new(store));
            pass(Path::new(store), endpoint, key, name)?
        }
        ["enter", name] => return enter(name),
        ["review", pr, head] => super::landing::manual::review(pr.parse()?, head)?,
        ["screens", merge] => super::landing::screens::capture(merge)?,
        ["land", endpoint, key, task, pr, mode, options @ ..] => super::landing::manual::land(
            endpoint,
            Path::new(key),
            task,
            pr.parse()?,
            mode,
            options,
        )?,
        ["offer", provider, capabilities @ ..] => machines::pull::offer(provider, capabilities)?,
        ["pull", store, endpoint, key, "--host", host] => {
            machines::host::serve(Path::new(store), endpoint, Path::new(key), host)?
        }
        ["peer", store, endpoint, target, "--", command @ ..] if !command.is_empty() => {
            machines::peer::tick(Path::new(store), endpoint, target, command)?
        }
        ["pull", store, endpoint, key, session] => {
            machines::pull::pull(Path::new(store), endpoint, Path::new(key), session)?
        }
        ["survey"] => serde_json::to_value(machines::survey(&base()?)?.0)?,
        ["merged"] => super::landing::manual::merged()?,
        ["integrations", store] => super::landing::retire::integrations(Path::new(store))?,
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
