use super::{
    Result, machines, overlord, rotation,
    rotation_generated::{self as rules, Allowance, CliVerdict, Switch},
    seat_settings::Settings,
};
use serde_json::Value;
use std::{
    path::Path,
    process::{Child, Command},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone)]
pub(in crate::workspace) struct Admitted {
    cli: String,
    model: Option<String>,
    _sealed: (),
}

impl Admitted {
    pub(in crate::workspace) fn cli(&self) -> &str {
        &self.cli
    }

    pub(in crate::workspace) fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::workspace) struct CliRefusal {
    pub verdict: CliVerdict,
    pub reason: String,
}

impl CliRefusal {
    pub(in crate::workspace) fn with_detail(mut self, detail: Option<String>) -> Self {
        if let Some(detail) = detail {
            self.reason = match self.verdict {
                CliVerdict::SettingsUnreadable => detail,
                CliVerdict::QuotaUnreadable => format!("Refused: {}; {detail}", self.reason),
                _ => self.reason,
            };
        }
        self
    }
}

impl std::fmt::Display for CliRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for CliRefusal {}

pub(in crate::workspace) struct Facts<'a> {
    pub settings: std::result::Result<&'a Settings, &'a str>,
    pub base: Option<&'a str>,
    pub quotas: &'a Value,
    pub credits: Option<&'a machines::credit::Reading>,
    pub automatic: bool,
}

impl Facts<'_> {
    pub(in crate::workspace) fn admit(
        &self,
        cli: &str,
        binding: Option<&ac_agents::account::Binding>,
        opencode_pair: bool,
    ) -> std::result::Result<Admitted, CliRefusal> {
        let (state, skip, switch_err) = switch_state(self.settings, self.automatic, self.base);
        let switch = if state == Switch::On && skip.iter().any(|name| name == cli) {
            Switch::Skipped
        } else {
            state
        };
        let models = self
            .settings
            .ok()
            .map(|settings| settings.models_for(cli))
            .unwrap_or_default();
        let (allowances, _) = match self.settings {
            Ok(_) => decide(
                cli,
                binding,
                super::seat::agents_path().ok().as_deref(),
                rotation::accounts(self.quotas),
                self.credits,
                now_ms(),
                opencode_pair,
                &models,
            )?,
            Err(_) => (
                vec![Allowance::Unreadable; models.len().max(1)],
                Allowance::Unreadable,
            ),
        };
        admit(cli, switch, &models, &allowances).map_err(|r| r.with_detail(switch_err))
    }
}

pub(in crate::workspace) fn model_group(cli: &str, model: &str) -> Option<&'static str> {
    if cli != "agy" {
        return None;
    }
    let model = model.to_ascii_lowercase();
    if model.contains("gemini") {
        Some("Gemini Models")
    } else if ["claude", "sonnet", "opus", "gpt", "codex"]
        .iter()
        .any(|part| model.contains(part))
    {
        Some("Claude and GPT models")
    } else {
        None
    }
}

pub(super) fn model_allowance(
    cli: &str,
    model: &str,
    account: Option<&str>,
    accounts: &[Value],
    credits: Option<&machines::credit::Reading>,
    now_ms: u64,
) -> Allowance {
    if uses_credits(cli) {
        return allowance_of(credits.and_then(|reading| reading.allows_model(model, now_ms)));
    }
    let Some(spec) = ac_agents::worker::worker(cli) else {
        return Allowance::Unreadable;
    };
    let Some(row) = account.and_then(|id| rotation::matching_account(accounts, id, spec.provider))
    else {
        return Allowance::Unreadable;
    };
    if cli == "claude" {
        let Some(general) = rotation::observed(row, now_ms) else {
            return Allowance::Unreadable;
        };
        if !general.positive {
            return Allowance::Exhausted;
        }
        if let Some(keys) = row["model_windows"].as_object()
            && let Some(key) = keys
                .keys()
                .find(|key| model == key.as_str() || model.contains(key.as_str()))
        {
            return match rotation::observed_model(row, key, now_ms) {
                Some(quota) if quota.positive => Allowance::Left,
                Some(_) => Allowance::Exhausted,
                None => Allowance::Unreadable,
            };
        }
        return Allowance::Left;
    }
    if cli == "agy" {
        let Some(group) = model_group(cli, model) else {
            return Allowance::Unreadable;
        };
        if !row["groups"][group].is_null() {
            return match rotation::observed_group(row, group, now_ms) {
                Some(quota) if quota.positive => Allowance::Left,
                Some(_) => Allowance::Exhausted,
                None => Allowance::Unreadable,
            };
        }
        if group == "Gemini Models" {
            return allowance_of(rotation::observed(row, now_ms).map(|quota| quota.positive));
        }
        return Allowance::Unreadable;
    }
    allowance_of(rotation::observed(row, now_ms).map(|quota| quota.positive))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn decide(
    cli: &str,
    binding: Option<&ac_agents::account::Binding>,
    path: Option<&Path>,
    accounts: &[Value],
    credits: Option<&machines::credit::Reading>,
    now_ms: u64,
    opencode_pair: bool,
    models: &[String],
) -> std::result::Result<(Vec<Allowance>, Allowance), CliRefusal> {
    let found = binding
        .is_none()
        .then(|| rotation::discovered_binding(cli).ok())
        .flatten();
    let binding = binding.or(found.as_ref());
    let account = binding.map(|b| b.account());
    let unreadable = !uses_credits(cli) && binding.is_some_and(rotation::usage_unreadable);
    let entries = match path.map(rotation::configured).transpose() {
        Err(error) => {
            return Err(CliRefusal {
                verdict: CliVerdict::SettingsUnreadable,
                reason: error.to_string(),
            });
        }
        Ok(entries) => entries.flatten(),
    };
    let listed = entries.as_ref().is_some_and(|entries| {
        account.is_some_and(|account| rotation::names_account(entries, cli, account))
    });
    if !listed && (entries.is_some() || unreadable) {
        let reason = if unreadable {
            "another provider bills the profile, so ac cannot read its usage; nothing was started"
                .to_owned()
        } else {
            format!("{cli} is not named in this machine's worker-agents.json")
        };
        return Err(CliRefusal {
            verdict: CliVerdict::QuotaUnreadable,
            reason,
        });
    }
    let reading = read_allowance(cli, account, accounts, credits, now_ms);
    let free = cli == "opencode"
        && (binding.is_none()
            || opencode_pair
            || models
                .first()
                .is_some_and(|model| model.starts_with("opencode/")));
    let allowance = match free || (unreadable && listed) {
        true => Allowance::Uncounted,
        false => reading,
    };
    let allowances = if models.is_empty() {
        vec![allowance]
    } else if free || (unreadable && listed) {
        vec![Allowance::Uncounted; models.len()]
    } else {
        models
            .iter()
            .map(|model| model_allowance(cli, model, account, accounts, credits, now_ms))
            .collect()
    };
    Ok((allowances, reading))
}

pub(in crate::workspace) fn verdict_reason(verdict: CliVerdict, cli: Option<&str>) -> String {
    match verdict {
        CliVerdict::Allow => String::new(),
        CliVerdict::SettingsUnreadable => "Start settings are unreadable".to_owned(),
        CliVerdict::Off => "The start switch is off in Settings".to_owned(),
        CliVerdict::Skipped => match cli {
            Some(name) => format!("{name} is skipped on this machine in Settings"),
            None => "Every worker CLI is skipped on this machine in Settings".to_owned(),
        },
        CliVerdict::Exhausted => {
            format!("{} quota or balance is exhausted", cli.unwrap_or("worker"))
        }
        CliVerdict::QuotaUnreadable => {
            format!("{} quota or balance is unreadable", cli.unwrap_or("worker"))
        }
    }
}

pub(in crate::workspace) fn admit(
    cli: &str,
    switch: Switch,
    models: &[String],
    allowances: &[Allowance],
) -> std::result::Result<Admitted, CliRefusal> {
    if cli == "pi" && models.is_empty() {
        return Err(CliRefusal {
            verdict: CliVerdict::QuotaUnreadable,
            reason: "Pi needs a model in Settings".to_owned(),
        });
    }
    let defaults = [Allowance::Unreadable];
    let allowances = if allowances.is_empty() {
        &defaults[..]
    } else {
        allowances
    };
    let admission = rules::admit_cli(switch, allowances);
    if admission.verdict == CliVerdict::Allow {
        let model = if models.is_empty() {
            None
        } else {
            Some(
                models
                    .get(admission.index as usize)
                    .cloned()
                    .ok_or_else(|| CliRefusal {
                        verdict: CliVerdict::QuotaUnreadable,
                        reason: format!("No model selected for {cli}"),
                    })?,
            )
        };
        Ok(Admitted {
            cli: cli.to_owned(),
            model,
            _sealed: (),
        })
    } else {
        Err(CliRefusal {
            verdict: admission.verdict,
            reason: verdict_reason(admission.verdict, Some(cli)),
        })
    }
}

pub(in crate::workspace) fn peer_switch(skip: &[String], cli: &str) -> Switch {
    if skip.iter().any(|name| name == cli) {
        Switch::Skipped
    } else {
        Switch::On
    }
}

pub(in crate::workspace::worker) fn allowance_of(positive: Option<bool>) -> Allowance {
    match positive {
        Some(true) => Allowance::Left,
        Some(false) => Allowance::Exhausted,
        None => Allowance::Unreadable,
    }
}

fn switch_state(
    settings: std::result::Result<&Settings, &str>,
    automatic: bool,
    base: Option<&str>,
) -> (Switch, Vec<String>, Option<String>) {
    let host = || {
        let base = base.ok_or("Set AC_OVERLORD to the overlord daemon's address")?;
        super::seat_settings::here(base)
    };
    match settings {
        Err(error) => (Switch::Unreadable, Vec::new(), Some(error.to_owned())),
        Ok(settings) if automatic && !settings.enabled => (Switch::Off, Vec::new(), None),
        Ok(settings) => match settings.skipped_here(host) {
            Err(error) => (Switch::Unreadable, Vec::new(), Some(error.to_string())),
            Ok(skip) => (Switch::On, skip, None),
        },
    }
}

pub(in crate::workspace) fn uses_credits(cli: &str) -> bool {
    ac_agents::worker::turn(cli).is_some_and(|spec| spec.credits)
}

pub(in crate::workspace) fn read_allowance(
    cli: &str,
    account: Option<&str>,
    accounts: &[Value],
    credits: Option<&machines::credit::Reading>,
    now_ms: u64,
) -> Allowance {
    let positive = if uses_credits(cli) {
        credits.and_then(|reading| reading.has_balance(now_ms))
    } else {
        ac_agents::worker::worker(cli).and_then(|spec| {
            rotation::matching_account(accounts, account?, spec.provider)
                .and_then(|row| rotation::observed(row, now_ms))
                .map(|quota| quota.positive)
        })
    };
    allowance_of(positive)
}

pub(in crate::workspace) fn quotas(base: Option<&str>) -> Value {
    base.and_then(|url| overlord::quotas(url).ok())
        .unwrap_or_default()
}

pub(in crate::workspace) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub(in crate::workspace) fn read_credits(
    store: Option<&Path>,
    cli: &str,
) -> Option<machines::credit::Reading> {
    uses_credits(cli)
        .then(|| store.and_then(|root| machines::local_credits(root, cli)))
        .flatten()
}

pub(in crate::workspace) fn spawn_cli(
    _admitted: &Admitted,
    command: &mut Command,
) -> std::io::Result<Child> {
    command.spawn()
}

#[derive(Debug, PartialEq)]
pub(super) enum Stop {
    Off,
    Unreadable(String),
    Skipped,
    Overloaded,
}

impl Stop {
    pub(super) fn act(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Skipped => "skipped",
            Self::Overloaded => "overloaded",
            Self::Unreadable(_) => "unreadable",
        }
    }

    pub(super) fn says(&self) -> String {
        match self {
            Self::Off => verdict_reason(CliVerdict::Off, None),
            Self::Unreadable(error) => error.clone(),
            Self::Skipped => verdict_reason(CliVerdict::Skipped, None),
            Self::Overloaded => "overloaded".to_owned(),
        }
    }
}

pub(super) struct Admission {
    pub(super) skipped: Vec<String>,
    pub(super) stop: Option<Stop>,
}

pub(super) fn here(settings: Result<Settings>) -> Admission {
    let base = super::base().ok();
    let error = settings.as_ref().err().map(ToString::to_string);
    let (state, skipped, err) = switch_state(
        settings
            .as_ref()
            .map_err(|_| error.as_deref().unwrap_or("")),
        true,
        base.as_deref(),
    );
    let stop = match state {
        Switch::Unreadable => {
            Some(Stop::Unreadable(err.unwrap_or_else(|| {
                verdict_reason(CliVerdict::SettingsUnreadable, None)
            })))
        }
        Switch::Off => Some(Stop::Off),
        Switch::Skipped => Some(Stop::Skipped),
        Switch::On => {
            let none = ac_agents::worker::WORKERS
                .iter()
                .all(|cli| skipped.iter().any(|s| s == cli.name));
            none.then_some(Stop::Skipped)
                .or_else(|| super::machines::overloaded_now().then_some(Stop::Overloaded))
        }
    };
    Admission { skipped, stop }
}

pub(super) fn wake(settings: Result<Settings>) -> Admission {
    let mut admission = here(settings);
    if admission.stop.is_none()
        && let Err(error) =
            super::seat::agents_path().and_then(|path| rotation::configured(&path).map(|_| ()))
    {
        admission.stop = Some(Stop::Unreadable(error.to_string()));
    }
    admission
}

pub(super) fn selection(settings: Result<Settings>) -> Result<Vec<String>> {
    let admission = here(settings.map(|mut settings| {
        settings.enabled = true;
        settings
    }));
    match admission.stop {
        Some(Stop::Overloaded) => Ok(admission.skipped),
        Some(stop) => Err(stop.says().into()),
        None => Ok(admission.skipped),
    }
}
