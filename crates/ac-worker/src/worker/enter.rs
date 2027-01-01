use super::{
    Result, accounts,
    admission::{self, Admitted},
    launch::{self, PiCredential},
    machines, opencode, pi_setup,
    rotation_generated::Switch,
    seat_settings, slot_files, this_machine,
};
use crate::slots;
use ac_agents::account::Binding;
use serde_json::Value;
use std::{fs, io::Write, path::Path, process::Command};

type Record<'a> = &'a dyn Fn(&str, String) -> Result<()>;

pub(super) fn enter(name: &str) -> Result<()> {
    let (token, tree, files, mut record) = slot_files::held(name)?;
    let write = |file: &str, value: String| slot_files::write(&token, files.join(file), value);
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
    let started = write!(mark, "{}", std::process::id())
        .map_err(Into::into)
        .and_then(|()| prepare(&mut record, (&tree, &files), &write))
        .and_then(|(admitted, mut command, credential)| {
            let mut child = admission::spawn_cli(&admitted, &mut command)?;
            if let Err(error) = write("agent", child.id().to_string()) {
                // A child without its PID record cannot be followed by the starter.
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
            Ok((child, credential))
        });
    let (mut child, credential) = match started {
        Ok(started) => started,
        Err(error) => {
            write("status", format!("not started: {error}"))?;
            write("exit", String::new())?;
            slots::with_claim(&token, |_| fs::remove_file(files.join("entered")))??;
            return Err(error);
        }
    };
    let code = child.wait()?.code();
    drop(credential);
    write(
        "status",
        code.map_or("signal".into(), |code| code.to_string()),
    )
}

fn prepare(
    record: &mut Value,
    (tree, files): (&Path, &Path),
    write: Record<'_>,
) -> Result<(Admitted, Command, Option<PiCredential>)> {
    let agent = record["agent"].as_str().unwrap_or_default().to_owned();
    let (mut start, pair) = launch::begin(record, tree, files)?;
    let quotas = opencode::entry_quotas(record);
    let binding: Option<Binding> = serde_json::from_value(record["account_binding"].clone())?;
    let secret = match &binding {
        Some(binding) => binding.verified_provider_key(accounts::PROVIDER_KEYS)?,
        None => None,
    };
    let config = opencode::entry_config(binding.as_ref(), pair.as_ref(), record, quotas.as_ref());
    let mut command = match &binding {
        Some(binding) => binding.command(&agent)?,
        None => Command::new(&start.argv[0]),
    };
    command.current_dir(&start.cwd).env_clear();
    command.envs(
        std::env::vars_os()
            .filter(|(name, _)| name.to_str().is_some_and(|name| launch::kept(&start, name))),
    );
    let mut credential = None;
    if let Some(binding) = &binding {
        if agent == "pi" {
            let root = binding.pi_root()?;
            pi_setup::verify(&root, &binding.executable("pi")?)?;
            launch::ensure_pi_hardware_cursor(&root, &start.cwd)?;
        }
        credential = launch::sign_in(
            binding,
            secret.clone(),
            (record["model"].as_str(), || {
                launch::recorded_pi_concurrency(record)
            }),
            &mut start.argv,
            &mut command,
        )?;
    } else if agent == "pi" {
        return Err("Pi starts require a verified account binding".into());
    }
    if let Some(config) = &config {
        command.env("OPENCODE_CONFIG_CONTENT", config.to_string());
    }
    launch::git_identity(&mut command, record);
    command.args(&start.argv[1..]);
    opencode::record_fallback(record, config.as_ref(), write)?;
    if let Some(hold) = machines::network::before_start(record)? {
        return Err(format!("network hold {hold}").into());
    }
    let admitted = admit(record, &agent, binding.as_ref(), secret.as_ref())?;
    if admitted.model() != record["model"].as_str() {
        return Err("The model to start changed in Settings or allowance during setup".into());
    }
    Ok((admitted, command, credential))
}

fn admit(
    record: &Value,
    agent: &str,
    binding: Option<&Binding>,
    secret: Option<&(String, String)>,
) -> Result<Admitted> {
    let base = this_machine::base()
        .ok()
        .or_else(|| record["quota_base"].as_str().map(str::to_owned));
    let quotas = admission::account_quotas(agent, base.as_deref());
    if record["peer"] == true {
        let credits = admission::uses_credits(agent).then(|| machines::credit::collect(secret));
        let models: Vec<_> = record["model"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .collect();
        let (allowances, _) = admission::decide(
            agent,
            binding,
            this_machine::agents_path().ok().as_deref(),
            accounts::accounts(&quotas),
            credits.as_ref(),
            this_machine::now_ms(),
            &models,
        )?;
        return Ok(admission::admit(agent, Switch::On, &models, &allowances)?);
    }
    let store = record["store"].as_str().map(Path::new);
    let settings = store
        .ok_or_else(|| "Start store is missing from worker record".to_owned())
        .and_then(|store| seat_settings::saved(store).map_err(|e| e.to_string()));
    let credits = machines::credits(store, agent);
    let facts = admission::Facts {
        settings: settings.as_ref().map_err(String::as_str),
        base: base.as_deref(),
        quotas: &quotas,
        credits: credits.as_ref(),
        automatic: record["seat_start"] == true,
    };
    Ok(facts.admit(agent, binding)?)
}
