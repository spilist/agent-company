//! One current projection per repository destination. The existing workspace request
//! ledger retains each immutable transition and arbitrates competing writers.
use super::{Repository, generated};
use crate::workspace::{Command, Request, Result, store};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Target {
    key: String,
    host: String,
    executor: String,
    settings: BTreeMap<String, bool>,
    status: String,
    release: Option<String>,
    revision: Option<String>,
    observed: Option<String>,
    updated_at: String,
}

fn label(s: &str) -> bool {
    s.len() <= 63
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn name(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && !s.as_bytes()[0].is_ascii_digit()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn commit(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && s.bytes().any(|b| b != b'0')
}

impl Target {
    /// Keep every requirement, including those since removed from the vault.
    pub fn refresh(
        self,
        settings: &mut BTreeMap<String, bool>,
    ) -> Result<(String, String, Option<String>)> {
        if !generated::release_idle(true, false, &self.status) {
            return Err("Settle or withdraw the pending release before updating readiness".into());
        }
        for name in self.settings.into_keys() {
            settings.entry(name).or_insert(false);
        }
        if settings.len() > 128 {
            return Err("Combined settings exceed the 128 name limit".into());
        }
        Ok((self.host, self.executor, Some(self.key)))
    }
}

pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    use Command::{Release, ReleaseClaim, ReleaseObservation, ReleaseTarget};
    let (slug, destination) = match &request.command {
        ReleaseTarget {
            slug, destination, ..
        }
        | Release {
            slug, destination, ..
        }
        | ReleaseClaim {
            slug, destination, ..
        }
        | ReleaseObservation {
            slug, destination, ..
        } => (slug, destination),
        _ => return Err("Expected a release operation".into()),
    };
    let mut repo: Repository = crate::journal::store::load(
        db,
        "SELECT document FROM workspace_repositories WHERE slug=?1",
        slug,
    )?;
    let targets = &mut repo.release_targets;
    let previous = targets.get_mut(destination);
    let target = match &request.command {
        ReleaseTarget {
            host,
            executor,
            settings,
            expected,
            ..
        } => {
            if !label(destination)
                || !label(host)
                || settings.len() > 128
                || !settings.keys().all(|s| name(s))
            {
                return Err("Use short destination and host labels and up to 128 environment variable names with readiness flags".into());
            }
            store::load_session(db, executor)?;
            if crate::workspace::generated::reserved(executor) {
                return Err("A dedicated registered executor session is required".into());
            }
            let current = previous.as_ref().map(|t| &t.key) == expected.as_ref();
            if !generated::release_idle(
                current,
                true,
                previous.as_ref().map_or("idle", |t| &t.status),
            ) {
                return Err(
                    "Read the latest target and settle any outstanding release first".into(),
                );
            }
            if previous.is_none() && targets.len() >= 16 {
                return Err("A repository can register up to 16 destinations".into());
            }
            targets
                .entry(destination.clone())
                .insert_entry(Target {
                    key: request.key.clone(),
                    host: host.clone(),
                    executor: executor.clone(),
                    settings: settings.clone(),
                    status: "idle".into(),
                    revision: None,
                    observed: None,
                    release: None,
                    updated_at: at.into(),
                })
                .into_mut()
        }
        Release {
            revision, expected, ..
        } => {
            let t = previous.ok_or("Register a release target first")?;
            if !generated::release_idle(t.key == *expected, false, &t.status)
                || !t.settings.values().all(|v| *v)
            {
                return Err(
                    "Read the latest target, settle pending work and check required settings"
                        .into(),
                );
            }
            if !commit(revision) {
                return Err("Name a full lowercase Git commit".into());
            }
            t.status = "requested".into();
            t.release = Some(request.key.clone());
            t.revision = Some(revision.clone());
            t.observed = None;
            t
        }
        ReleaseClaim {
            host,
            release,
            verified_revision,
            ..
        } => {
            let t = previous.ok_or("Unknown release target")?;
            if !generated::release_step(
                t.executor == request.actor,
                &t.host == host,
                &t.key == release,
                true,
                &t.status,
            ) || t.revision.as_ref() != Some(verified_revision)
            {
                return Err(
                    "Only the designated executor can claim the requested, verified revision once"
                        .into(),
                );
            }
            t.status = "uncertain".into();
            t
        }
        ReleaseObservation {
            host,
            claim,
            observed,
            ..
        } => {
            let t = previous.ok_or("Unknown release target")?;
            if !generated::release_step(
                t.executor == request.actor,
                &t.host == host,
                &t.key == claim,
                false,
                &t.status,
            ) || !(commit(observed) || observed == "absent")
            {
                return Err("The designated executor must read back a settled commit or confirmed absence for the current claim".into());
            }
            t.status = generated::release_result(
                t.revision.as_deref().ok_or("Missing revision")?,
                observed,
            );
            t.observed = Some(observed.clone());
            t
        }
        _ => unreachable!(),
    };
    target.key.clone_from(&request.key);
    target.updated_at = at.into();
    let result = json!({"slug":slug,"destination":destination,"target":target});
    db.execute(
        "UPDATE workspace_repositories SET document=?2 WHERE slug=?1",
        params![slug, serde_json::to_string(&repo)?],
    )?;
    Ok(result)
}
