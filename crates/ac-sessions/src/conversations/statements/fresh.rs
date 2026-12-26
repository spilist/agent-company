use super::{Found, Statement, statements};
use crate::{
    conversations::{Result, input_db_path},
    source_inventory::generated::Sender,
};
use hook::{HookData, read_hook};
use reconcile::reconcile;
use serde::Serialize;
use source::{Verified, catch_up, still_current};
use std::path::Path;

type HookResult = std::result::Result<HookData, String>;

mod evidence;
mod hook;
mod reconcile;
mod source;

pub use reconcile::Captures;
pub use source::SourceState;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Freshness {
    #[serde(skip)]
    pub session: String,
    pub read_through: Option<String>,
    pub captured_later: Option<u64>,
    pub captures: Option<Captures>,
    pub sources: Vec<SourceState>,
    pub deliveries_read: bool,
    pub unread: Vec<String>,
}

#[derive(Debug)]
pub struct FreshRead {
    pub found: Found,
    pub freshness: Freshness,
}

pub fn warnings(freshness: &Freshness) -> Vec<String> {
    let withdrawn = freshness
        .captures
        .as_ref()
        .map(Captures::withdrawn_ids)
        .unwrap_or_default();
    let note = (!withdrawn.is_empty()).then(|| {
        format!(
            "Session {}: captured prompt(s) {withdrawn:?} were withdrawn before delivery; the agent never received them.",
            freshness.session
        )
    });
    let coverage = match freshness.captured_later {
        Some(0) if freshness.unread.is_empty() => Vec::new(),
        Some(n) => vec![format!(
            "Coverage for session {}: {n} person statement(s) captured after the archived read are not in STORE; rerun after importing the source.",
            freshness.session
        )],
        None => vec![format!(
            "Coverage unknown for session {}: {}",
            freshness.session,
            if freshness.unread.is_empty() {
                "freshness could not be verified".to_owned()
            } else {
                freshness.unread.join("; ")
            }
        )],
    };
    coverage.into_iter().chain(note).collect()
}

fn note(unread: &mut Vec<String>, reason: String) {
    if !unread.iter().any(|existing| existing == &reason) {
        unread.push(reason);
    }
}

fn check_hook(unread: &mut Vec<String>, hook: &HookData, session: &str) {
    if hook.rows.is_empty() {
        note(
            unread,
            format!(
                "no prompt capture is recorded for session {session}; later terminal inputs are unknown"
            ),
        );
    }
    if hook.null_source_rows > 0 {
        note(
            unread,
            format!(
                "{} captured prompt row(s) have no recorded source log; freshness is unknown",
                hook.null_source_rows
            ),
        );
    }
    if hook.gaps > 0 {
        note(
            unread,
            format!(
                "{} missing-prompt gap(s) are recorded for session {session}; freshness is unknown",
                hook.gaps
            ),
        );
    }
}

fn verify_sources(
    session: &str,
    initial: &HookResult,
    fresh: HookResult,
    found: &Found,
    unread: &mut Vec<String>,
) -> Option<Captures> {
    match (initial, fresh) {
        (Ok(initial_hook), Ok(fresh)) => {
            check_hook(unread, &fresh, session);
            if fresh.rows != initial_hook.rows
                || fresh.source_pairs != initial_hook.source_pairs
                || fresh.gaps != initial_hook.gaps
            {
                note(
                    unread,
                    "prompt capture changed during the read; rerun to verify freshness".into(),
                );
            }
            let evidence: Vec<_> = fresh
                .source_pairs
                .iter()
                .map(|(provider, log)| evidence::read(provider, Path::new(log)))
                .collect();
            let captures = reconcile(&fresh, &found.archived_users, &evidence);
            let unmatched = captures.unmatched_ids.len();
            if unmatched > 0 {
                note(
                    unread,
                    format!(
                        "{unmatched} captured prompt(s) could not be matched to archived user events; freshness is unknown"
                    ),
                );
            }
            Some(captures)
        }
        (Ok(_), Err(reason)) => {
            note(
                unread,
                format!(
                    "prompt capture store could not be re-read ({reason}); freshness is unknown"
                ),
            );
            None
        }
        _ => None,
    }
}

fn read_verified(
    root: &Path,
    deliveries: &Path,
    session: &str,
    sender: Sender,
) -> Result<FreshRead> {
    let hook_path = input_db_path();
    let mut unread = Vec::new();
    let initial = read_hook(&hook_path, session);
    let mut sources = Vec::new();
    let mut verified: Vec<Verified> = Vec::new();
    match &initial {
        Err(reason) => note(&mut unread, reason.clone()),
        Ok(hook) => {
            check_hook(&mut unread, hook, session);
            for (agent, log) in &hook.source_pairs {
                let (state, verified_one) = catch_up(root, agent, log, session);
                if let Some(error) = &state.error {
                    note(&mut unread, format!("source {log}: {error}"));
                }
                sources.push(state);
                if let Some(verified_one) = verified_one {
                    verified.push(verified_one);
                }
            }
        }
    }
    let found = match statements(root, deliveries, session, sender) {
        Ok(found) => found,
        Err(error) => {
            if unread.is_empty() {
                return Err(error);
            }
            return Err(format!("{error}; coverage: {}", unread.join("; ")).into());
        }
    };
    let deliveries_read = found.deliveries_read;
    if !deliveries_read {
        note(
            &mut unread,
            "delivery table was not read; person attribution and freshness are unknown".into(),
        );
    }
    let captures = verify_sources(
        session,
        &initial,
        read_hook(&hook_path, session),
        &found,
        &mut unread,
    );
    for source in &verified {
        if let Err(error) = still_current(root, session, source) {
            note(&mut unread, error);
        }
    }
    if sources.is_empty() || sources.len() != verified.len() {
        note(
            &mut unread,
            "no complete verified source log covers this session; freshness is unknown".into(),
        );
    }
    let captured_later = (unread.is_empty()
        && deliveries_read
        && captures.is_some()
        && initial.is_ok()
        && !sources.is_empty()
        && sources.len() == verified.len())
    .then_some(0);
    let freshness = Freshness {
        session: session.to_owned(),
        read_through: found.archived_through.clone(),
        captured_later,
        captures,
        sources,
        deliveries_read,
        unread,
    };
    Ok(FreshRead { found, freshness })
}

pub fn read_fresh(
    root: &Path,
    deliveries: &Path,
    session: &str,
    sender: Sender,
) -> Result<FreshRead> {
    read_verified(root, deliveries, session, sender)
}

pub fn status(
    session: &str,
    statements: Vec<Statement>,
    freshness: Freshness,
) -> serde_json::Value {
    serde_json::json!({
        "session": session,
        "statements": statements,
        "freshness": freshness,
    })
}
