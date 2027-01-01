use super::{
    Result, accounts, admission, client, generated, holdings, machines, overlord,
    prompt::prompt_tail,
    rotation, seat, seat_settings,
    slot_files::held,
    this_machine::base,
    trust_alert,
    view::{conversation, named, repository, source},
    window::{self, window},
};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn start(
    store: &Path,
    endpoint: &str,
    names: [&str; 5],
    landing: seat::LandingLoad,
) -> Result<Value> {
    let [by, name, task, requested, target] = names;
    crate::journal::store::validate_key(name)?;
    let _launch_lock = holdings::launch_lock(store, task)?;
    if held(name).is_ok() {
        return Err(format!("Worker {name} already holds a slot; follow it with pass").into());
    }
    let (base, store) = (base()?, fs::canonicalize(store)?);
    let starter = fs::read_to_string(by)?;
    let starter = starter.split_once(':').map(|(session, _)| session);
    if starter.is_none_or(crate::generated::reserved) {
        return Err("Refused: KEY is the credential file of the registered session that starts the worker, not the commander's or the administration's".into());
    }
    let by_path = Path::new(by);
    let view = client::json_call(endpoint, by_path, client::WORKERS, None)?;
    if named(&view["sessions"], "id", &json!(name)).is_some() {
        return Err(format!("Worker name {name} is already registered; choose a new name").into());
    }
    source(&view, &json!(task))?;
    conversation(&view, &json!(task), name)?;
    let selected = if requested.is_empty() {
        Some(rotation::select(&store, &base)?)
    } else {
        let worker = ac_agents::worker::worker(requested).ok_or("AGENT is not a known agent")?;
        if ac_agents::agent(requested).is_none()
            && !overlord::capabilities(&base).is_ok_and(|caps| overlord::observes(&caps, worker))
        {
            return Err(format!("Refused: this Overlord needs an enabled built-in {requested} observer; no slot was claimed").into());
        }
        None
    };
    let named = match &selected {
        None if ac_agents::account::start_binds_its_login(requested)? => {
            Some(accounts::discovered_binding(requested)?)
        }
        _ => None,
    };
    let agent = selected.as_ref().map_or(requested, |s| s.agent.as_str());
    let admitted = match &selected {
        Some(selected) => selected.admitted.clone(),
        None => {
            let settings = seat_settings::saved(&store).map_err(|e| e.to_string());
            let snap = admission::account_quotas(agent, Some(&base));
            let credits = machines::credits(Some(&store), agent);
            let facts = admission::Facts {
                settings: settings.as_ref().map_err(String::as_str),
                base: Some(&base),
                quotas: &snap,
                credits: credits.as_ref(),
                automatic: false,
            };
            facts.admit(agent, named.as_ref())?
        }
    };
    let delivery = overlord::capabilities(&base)
        .ok()
        .and_then(|caps| overlord::delivers(&caps, agent));
    let supported = ac_agents::worker::worker(agent).is_none_or(|worker| {
        worker.delivery_supported(
            selected.as_ref().map(|s| s.binding.opencode_db()),
            admitted.model(),
        )
    });
    if delivery == Some(false) || (delivery == Some(true) && !supported) {
        eprintln!(
            "Warning: {agent} cannot receive ac messages in this start mode; main sees delivery:false and its answered work waits until this window ends"
        );
    }
    let slug = repository(&view, &json!(task))?;
    if slug == "ac"
        && generated::landing_full(landing(
            &crate::storage::read_database(&store.join("journal.sqlite3"))
                .map_err(|e| e.to_string())?,
        )?)
    {
        return Err("Landing backlog has priority for this repository".into());
    }
    let checkout = crate::repositories::checkout(&slug).ok_or_else(|| {
        format!(
            "This machine has no checkout for repository {slug}; map it in {}",
            crate::repositories::host_file()
                .map_or("AC_REPOSITORIES".into(), |f| f.display().to_string())
        )
    })?;
    let mut record = json!({"task":task,"repository":slug,"agent":agent,"seat_start":false});
    if let Some(selected) = &selected {
        record["account_binding"] = serde_json::to_value(&selected.binding)?;
        selected.record(&mut record);
    }
    if let Some(binding) = &named {
        record["account_binding"] = serde_json::to_value(binding)?;
    }
    let tail = prompt_tail(&view, task, &slug);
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
