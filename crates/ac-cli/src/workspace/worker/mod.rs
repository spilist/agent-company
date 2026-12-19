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

mod agy;
mod commands;
mod exit_summary;
pub use commands::{check, run};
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
mod pi_setup;
mod reclaim;
mod shortcut;
mod sweep;
use launch::{KEPT, begin, entry_config, record_fallback};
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
            if window::exit_status(&files).is_some() {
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
    record["free_exhausted"] = Value::Null;
    let write = |file: &str, value: String| window::write(&token, files.join(file), value);
    if std::env::var("TMUX_PANE").ok().map(Value::from) != Some(record["pane"].clone()) {
        return Err(format!("Refused: this is not the pane recorded for worker {name}").into());
    }
    let opened = slots::with_claim(&token, |_| {
        let mark = fs::File::create_new(files.join("entered"))?;
        for file in ["status", "exit"] {
            match fs::remove_file(files.join(file)) {
                Ok(()) => (),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                Err(error) => {
                    let _ = fs::remove_file(files.join("entered"));
                    return Err(error);
                }
            }
        }
        Ok::<_, std::io::Error>(mark)
    })?;
    let mut mark =
        opened.map_err(|error| format!("Refused: worker {name} could not enter ({error})"))?;
    let record_not_started = |error: String| -> Result<()> {
        write("status", format!("not started: {error}"))?;
        write("exit", String::new())?;
        slots::with_claim(&token, |_| fs::remove_file(files.join("entered")))??;
        Ok(())
    };
    if let Err(error) = write!(mark, "{}", std::process::id()) {
        record_not_started(error.to_string())?;
        return Err(error.into());
    }
    let (mut start, pair) = match begin(&record, &tree, &files) {
        Ok(begun) => begun,
        Err(error) => {
            record_not_started(error.to_string())?;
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
            match serde_json::from_value(record["account_binding"].clone()) {
                Ok(binding) => binding,
                Err(error) => {
                    record_not_started(error.to_string())?;
                    return Err(error.into());
                }
            };
        match binding.verified_provider_key(rotation::PROVIDER_KEYS) {
            Ok(read) => provider_key = read,
            Err(error) => {
                record_not_started(error.to_string())?;
                return Err(error);
            }
        }
        Some(binding)
    };
    let entry_config = entry_config(binding.as_ref(), pair.as_ref(), &record, snapshot.as_ref());
    let mut pi_limit = None;
    let mut pi_root = None;
    if record["agent"] == "pi" {
        let checked: Result<std::path::PathBuf> = binding
            .as_ref()
            .ok_or_else(|| "Pi starts require a verified account binding".into())
            .and_then(|binding| {
                let root = binding.pi_root()?;
                pi_setup::verify(&root, &binding.executable("pi")?)?;
                Ok(root)
            });
        match checked {
            Ok(root) => {
                pi_root = Some(root.clone());
                pi_setup::add_session_dir(&mut start.argv, &root);
                pi_setup::add_extensions(&mut start.argv, &root)
            }
            Err(error) => {
                record_not_started(error.to_string())?;
                return Err(error);
            }
        }
        match launch::recorded_pi_concurrency(&record) {
            Ok(limit) => pi_limit = limit,
            Err(error) => {
                record_not_started(error.to_string())?;
                return Err(error);
            }
        }
    }
    let acp_prompt = (record["agent"] == "agy").then(|| ac_agents::told(&files.join("prompt.txt")));
    let kept =
        |name: &str| KEPT.contains(&name) || name.starts_with("LC_") || start.env.contains(&name);
    let configured = (|| -> Result<_> {
        let mut command = match &binding {
            Some(b) => b.command(record["agent"].as_str().unwrap_or_default())?,
            None => std::process::Command::new(&start.argv[0]),
        };
        command.current_dir(&start.cwd);
        command.args(&start.argv[1..]).env_clear();
        command.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(kept)));
        if record["agent"] == "pi" {
            let overlord_socket = std::env::var_os("OVERLORD_SOCK");
            let root = pi_root.as_deref().ok_or("Pi start has no verified root")?;
            launch::ensure_pi_hardware_cursor(root, &start.cwd)?;
            launch::configure_pi_environment(
                &mut command,
                pi_limit.as_deref(),
                root,
                overlord_socket.as_deref(),
            );
        }
        let pi_credential = match (record["agent"] == "pi", provider_key) {
            (true, Some((variable, value))) if variable == "OPENGATEWAY_API_KEY" => {
                Some(launch::configure_pi_credential(&mut command, &value)?)
            }
            (true, Some((variable, _))) => {
                return Err(
                    format!("Pi start requires OPENGATEWAY_API_KEY, not {variable}").into(),
                );
            }
            (true, None) => return Err("Pi start requires its verified provider key".into()),
            (false, Some((variable, value))) => {
                command.env(variable, value);
                None
            }
            (false, None) => None,
        };
        if let Some(binding) = &binding {
            binding.apply(&mut command);
            if let Some(config) = &entry_config {
                command.env("OPENCODE_CONFIG_CONTENT", config.to_string());
            }
        }
        Ok((command, pi_credential))
    })();
    let (mut command, pi_credential) = match configured {
        Ok(configured) => configured,
        Err(error) => {
            record_not_started(error.to_string())?;
            return Err(error);
        }
    };
    if let Err(error) = record_fallback(&mut record, entry_config.as_ref(), write) {
        return record_not_started(error.to_string()).and(Err(error));
    }
    let hold = match machines::network::before_start(&record) {
        Ok(hold) => hold,
        Err(error) => {
            record_not_started(error.to_string())?;
            return Err(error);
        }
    };
    if let Some(hold) = hold {
        record_not_started(format!("network hold {hold}"))?;
        return Err(format!("Worker not started: {hold}").into());
    }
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
                        &files,
                        &tree,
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
    drop(pi_credential);
    write("status", status)?;
    turn.map(|_| ())
}
