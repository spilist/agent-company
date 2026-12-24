use super::{Result, client, credentials, delivery::overlord};
use crate::slots;
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

pub(in crate::workspace) mod admission;
mod start_failure;
pub(super) use start_failure::{Failing, StartFailure};

mod commands;
mod cron;
mod cron_limit;
mod cron_observe;
mod cron_recovery;
mod cron_work;
mod exit_summary;
pub use commands::{check, run};
pub(super) fn noted(request: Value) -> Result<Value> {
    cron_recovery::note(&request)?;
    Ok(request)
}
mod free_check;
mod fresh;
pub mod generated;
pub(super) mod holdings;
mod launch;
mod limit_peer;
mod limit_recovery;
#[cfg(test)]
mod loop_rows_tests;
mod lost_restart;
mod lost_seat;
pub(crate) mod machines;
pub(crate) mod next;
mod next_create;
pub(super) mod outcome;
mod pi_setup;
pub(crate) mod progress;
pub(crate) mod reclaim;
mod shortcut;
mod sweep;
use launch::{KEPT, begin, entry_config, record_fallback};
pub(in crate::workspace) use reclaim::base;
pub(super) use reclaim::repository;
use reclaim::{conversation, held, named, source};
mod pass;
use pass::pass;
pub(super) mod resume;
mod rotation;
pub mod rotation_generated;
pub(super) mod seat;
mod seat_backoff;
mod seat_idle;
pub(crate) mod seat_policy;
pub(in crate::workspace) mod seat_settings;
pub(crate) mod selection;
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
    let by_path = Path::new(by);
    let view = client::json_call(endpoint, by_path, client::WORKERS, None)?;
    if named(&view["sessions"], "id", &json!(name)).is_some() {
        return Err(format!("Worker name {name} is already registered; choose a new name").into());
    }
    if automatic {
        let main = crate::storage::read_database(&store.join("journal.sqlite3"))
            .map_err(|e| -> Box<dyn std::error::Error> { e.to_string().into() })
            .and_then(|db| crate::workspace::lifecycle::main_session(&db))
            .map_err(|error| {
                StartFailure::pre(format!(
                    "Task {task} was not rechecked because the store could not be read ({error}); nothing was started, try again"
                ))
            })?;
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
        (
            Some(rotation::select(&store, &base, automatic).map_err(StartFailure::every_task)?),
            None,
        )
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
    let admitted = match &selected {
        Some(selected) => selected.admitted.clone(),
        None => {
            let (b, unreadable, listed) = named
                .as_ref()
                .map_or((None, false, false), |(b, u, l)| (Some(b), *u, *l));
            let settings = crate::storage::read_database(&store.join("journal.sqlite3"))
                .map_err(|e| e.to_string())
                .and_then(|db| seat_settings::settings(&db).map_err(|e| e.to_string()));
            let snap = if agent != "pi" {
                admission::quotas(Some(&base))
            } else {
                Value::Null
            };
            let facts = admission::Facts {
                settings: settings.as_ref().map_err(String::as_str),
                base: Some(&base),
                quotas: &snap,
                store: Some(&store),
                automatic,
            };
            facts.admit(agent, b, unreadable && listed).map_err(|r| {
                r.with_detail((unreadable && !listed).then(|| admission::unlisted_detail(agent)))
            })?
        }
    };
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
            "Warning: {agent} cannot receive ac messages in this start mode; main sees delivery:false and its answered work waits until this window ends"
        );
    }
    let slug = repository(&view, &json!(task))?;
    if slug == "ac"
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
    if automatic {
        seat::record_start(&store, name, task)?;
    }
    let mut record = json!({"task":task,"agent":agent,"seat_start":automatic});
    if let Some(selected) = &selected {
        record["account_binding"] = serde_json::to_value(&selected.binding)?;
        selected.record(&mut record);
    }
    if let Some((binding, _, _)) = &named {
        record["account_binding"] = serde_json::to_value(binding)?;
    }
    if let Some(model) = model {
        record["model"] = json!(model);
    }
    let tail = prompt_tail(&view, task, &slug);
    let seat = automatic.then_some(store.as_path());
    let key = store.join(format!("credentials/{name}.key"));
    let window::Window::Started(mut record, files) = window(
        window::WindowStart {
            name,
            task,
            endpoint,
            target,
            base: &base,
            checkout: &checkout,
            key: &key,
            tail: &tail,
            seat,
            store: Some(&store),
        },
        record,
        &admitted,
    )?
    else {
        return Err("Unexpected network hold for local worker".into());
    };
    let pane = record["pane"].as_str().unwrap_or_default().to_owned();
    let cwd = record["cwd"].as_str().unwrap_or_default().to_owned();
    trust_alert::watch(
        trust_alert::Watch {
            endpoint,
            by_path,
            base: &base,
            name,
            agent,
            pane: &pane,
            cwd: &cwd,
            files: &files,
        },
        &mut record,
    );
    Ok(record)
}

fn enter(name: &str) -> Result<()> {
    let (token, tree, files, mut record) = held(name)?;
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
        if record["agent"] == "agy" {
            command.env("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1");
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
    let agent_name = record["agent"].as_str().unwrap_or_default();
    let is_peer = record["peer"] == true;
    let store_path = record[if is_peer { "peer_store" } else { "store" }]
        .as_str()
        .map(Path::new);
    let base_url = base()
        .ok()
        .or_else(|| record["quota_base"].as_str().map(str::to_owned));
    let unreadable = binding
        .as_ref()
        .is_some_and(|b| rotation::usage_unreadable(b) && agent_name != "pi");
    let listed = unreadable
        && seat::agents_path()
            .and_then(|p| rotation::configured(&p))
            .ok()
            .flatten()
            .zip(binding.as_ref())
            .is_some_and(|(e, b)| rotation::names_account(&e, agent_name, b.account()));
    let uncounted = (agent_name == "opencode" && pair.is_some()) || (unreadable && listed);
    let snap = if !uncounted && agent_name != "pi" {
        admission::quotas(base_url.as_deref())
    } else {
        Value::Null
    };
    let admitted = if is_peer {
        let allowance = if uncounted {
            rotation_generated::Allowance::Uncounted
        } else {
            let credits = admission::read_credits(store_path, agent_name);
            admission::read_allowance(
                agent_name,
                binding.as_ref().map(|b| b.account()),
                rotation::accounts(&snap),
                credits.as_ref(),
                admission::now_ms(),
            )
        };
        admission::admit(agent_name, rotation_generated::Switch::On, allowance)
    } else {
        let settings = store_path
            .ok_or_else(|| "Start store is missing from worker record".to_owned())
            .and_then(|s| {
                crate::storage::read_database(&s.join("journal.sqlite3")).map_err(|e| e.to_string())
            })
            .and_then(|db| seat_settings::settings(&db).map_err(|e| e.to_string()));
        let facts = admission::Facts {
            settings: settings.as_ref().map_err(String::as_str),
            base: base_url.as_deref(),
            quotas: &snap,
            store: store_path,
            automatic: record["seat_start"] == true,
        };
        facts.admit(agent_name, binding.as_ref(), uncounted)
    };
    let admitted = match admitted {
        Ok(admitted) => admitted,
        Err(refusal) => {
            record_not_started(refusal.reason.clone())?;
            return Err(refusal.into());
        }
    };
    let spawned = admission::spawn_cli(&admitted, &mut command);
    let status = match spawned {
        Ok(mut child) => {
            if let Err(error) = write("agent", child.id().to_string()) {
                // A child without its PID record cannot be followed by the starter.
                let _ = child.kill();
                let _ = child.wait();
                record_not_started(error.to_string())?;
                return Err(error);
            }
            let code = child.wait()?.code();
            code.map_or("signal".into(), |code| code.to_string())
        }
        Err(error) => {
            record_not_started(error.to_string())?;
            return Err(error.into());
        }
    };
    drop(pi_credential);
    write("status", status)
}
