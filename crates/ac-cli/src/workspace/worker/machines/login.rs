//! Fresh per-host agy login readings for the controller's login decision.
use super::{Profile, Survey, now, readings};
use crate::workspace::worker::rotation_generated as rules;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum LoginState {
    Required,
    SignedIn,
    Other,
}

pub(in crate::workspace) struct LoginWatch {
    pub host: String,
    pub fresh: bool,
    pub state: LoginState,
}

pub(in crate::workspace) fn watch(root: &Path) -> Vec<LoginWatch> {
    let (local, remote) = readings(root);
    let time = now();
    let mut out = Vec::new();
    if let Some(survey) = local.as_ref() {
        push(&mut out, survey, time);
    }
    for survey in remote.into_values().flatten() {
        push(&mut out, &survey, time);
    }
    out
}

fn push(out: &mut Vec<LoginWatch>, survey: &Survey, time: u64) {
    if survey.host.trim().is_empty() {
        return;
    }
    let fresh = rules::reading_fresh(survey.checked_at, time, None);
    let state = match survey.agents.get("agy").map(|r| r.profile) {
        Some(Profile::LoginRequired) => LoginState::Required,
        Some(Profile::Recognized) => LoginState::SignedIn,
        _ => LoginState::Other,
    };
    out.push(LoginWatch {
        host: survey.host.clone(),
        fresh,
        state,
    });
}

#[cfg(test)]
mod tests;
