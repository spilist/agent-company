use crate::worker::accounts;
use crate::worker::machines::survey::readings;
use crate::worker::rotation_generated as rules;
use crate::worker::seat_settings;
use crate::worker::this_machine::now_ms;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

pub fn panel(root: &Path, snapshot: &Value) -> Value {
    let at = now_ms();
    let (local, peers) = readings(root);
    let mut surveys = Vec::new();
    let mut credits = Vec::new();
    let settings = seat_settings::saved(root).ok();
    let state = |cli, reading: &super::credit::Reading| {
        reading.best(settings.as_ref()?.models_for(cli), at)
    };
    for survey in local.iter().chain(peers.values().flatten()) {
        for (cli, reading) in &survey.agents {
            if let Some(q) = &reading.quota {
                surveys.push(json!({
                    "host": survey.host, "checked_at": survey.checked_at, "cli": cli,
                    "quota": q, "fresh": q.fresh(at) && rules::reading_fresh(survey.checked_at, at, None)
                }));
            }
            if cli == "pi"
                && let Some(reading) = &reading.credits
            {
                let (error, snapshot) = match (reading.error, &reading.snapshot) {
                    (None, Some(snapshot)) if snapshot.currency == "USD" => (None, Some(snapshot)),
                    (Some(error), None) => (Some(error), None),
                    _ => (Some(super::credit::Error::Invalid), None),
                };
                credits.push(json!({
                    "host": survey.host, "checked_at": survey.checked_at, "cli": cli,
                    "fresh": reading.fresh(at) && rules::reading_fresh(survey.checked_at, at, None),
                    "observed_at": reading.observed_at, "error": error, "snapshot": snapshot,
                    "state": snapshot.and_then(|_| state(cli, reading))
                }));
            }
        }
    }
    let ledger = crate::storage::read_database(&root.join("usage.sqlite3"))
        .and_then(|db| {
            db.busy_timeout(std::time::Duration::from_millis(100))?;
            Ok(db)
        })
        .ok();
    json!({"updated_at":snapshot["updated_at"].as_u64().unwrap_or_default(),
           "accounts":accounts(snapshot, at, ledger.as_ref()), "surveys":surveys, "credits":credits})
}

fn accounts(snapshot: &Value, at: u64, ledger: Option<&rusqlite::Connection>) -> Vec<Value> {
    let mut groups = BTreeMap::new();
    for source in ["accounts", "shared_accounts"] {
        for a in snapshot[source].as_array().into_iter().flatten() {
            let Some(worker) = a["provider"].as_str().and_then(|p| {
                super::WORKERS
                    .iter()
                    .find(|w| w.provider == p || w.name == p)
            }) else {
                continue;
            };
            let Some(id) = a["id"].as_str().filter(|id| !id.trim().is_empty()) else {
                continue;
            };
            let origin = if source == "accounts" {
                "Local"
            } else {
                "Shared"
            };
            groups
                .entry((worker.provider, id, worker.name))
                .or_insert_with(Vec::new)
                .push((origin, a));
        }
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(index, ((provider, id, cli), rows))| {
            if let Some((_, local)) = rows.iter().find(|(source, _)| *source == "Local")
                && accounts::matching_account(accounts::accounts(snapshot), id, local["provider"].as_str().unwrap_or_default()).is_err()
            {
                return json!({"provider":provider,"cli":cli,"id":index.to_string(),
                    "source":"Local","updated_at":0,"current":false,"windows":[],
                    "error":"Conflicting local readings"});
            }
            let mut failures = Vec::new();
            let mut best = None;
            for (source, a) in rows {
                let updated = a["updated_at"].as_u64().unwrap_or_default();
                let valid = accounts::observed(a, at).is_ok();
                if !a["error"].is_null() {
                    let why = match a["error"].as_str() {
                        Some("login required") => "login required",
                        Some(s) if s.ends_with(" CLI not found by the service") => "CLI missing",
                        _ => "collection failed",
                    };
                    failures.push(format!("{source} {why}"));
                }
                let rank = (
                    valid,
                    rules::reading_fresh(updated, at, None),
                    updated,
                    source == "Local",
                );
                if best.is_none_or(|(old, _, _)| rank > old) {
                    best = Some((rank, source, a));
                }
            }
            let ((current, _, updated, _), source, a) = best.expect("nonempty account group");
            let windows: Vec<_> = a["windows"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .filter_map(|(i, w)| {
                    let remaining = w["remaining"]
                        .as_f64()
                        .filter(|n| (0.0..=100.0).contains(n))?;
                    Some(
                        json!({"label":ac_agents::account::display_period(w["label"].as_str()?,i),"remaining":remaining,
                "resets_at":w["resets_at"].as_u64().filter(|&t|t>0)}),
                    )
                })
                .collect();
            let expiries: Vec<_> = a["banked_expiries"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Value::as_u64)
                .collect();
            let number = ledger.and_then(|db| db.query_row(
                "SELECT number FROM accounts WHERE provider=? AND account=?",
                rusqlite::params![provider, crate::storage::digest(id.as_bytes())],
                |row| row.get::<_, i64>(0),
            ).ok());
            json!({"provider":provider,"cli":cli,"number":number,"id":index.to_string(),"updated_at":updated,"source":source,
            "current":current,"error":failures.join(" · "),"windows":windows,
            "banked":a["banked"].as_u64(),"banked_expires_at":a["banked_expires_at"].as_u64(),
            "banked_expiries":expiries})
        })
        .collect()
}

fn limit(
    cli: &str,
    reading: &crate::worker::machines::survey::Reading,
    current: bool,
    since: u64,
    now: u64,
) -> Value {
    match &reading.quota {
        Some(q) => {
            let fresh = current && q.fresh(now);
            let state = if !fresh {
                "expired"
            } else if q.positive {
                "available"
            } else {
                "at_limit"
            };
            json!({
                "cli": cli, "state": state, "updated_at": q.updated_at, "reset_at": q.reset_at,
                "fresh": fresh, "in_period": q.updated_at >= since && q.updated_at <= now,
            })
        }
        None => json!({
            "cli": cli, "state": "unknown", "updated_at": null, "reset_at": null,
            "fresh": false, "in_period": false,
        }),
    }
}

pub(crate) fn hosts(root: &Path, since: u64, now: u64) -> Vec<Value> {
    let (local, peers) = readings(root);
    let here = local.as_ref().map(|s| s.host.clone());
    std::iter::once((here, true, local))
        .chain(
            peers
                .into_iter()
                .map(|(host, survey)| (Some(host), false, survey)),
        )
        .map(|(host, local, survey)| {
            let checked_at = survey.as_ref().map(|s| s.checked_at);
            let fresh = checked_at.is_some_and(|t| rules::reading_fresh(t, now, None));
            let limits: Vec<Value> = survey
                .iter()
                .flat_map(|s| &s.agents)
                .map(|(cli, reading)| limit(cli, reading, fresh, since, now))
                .collect();
            json!({"host":host,"local":local,"checked_at":checked_at,"fresh":fresh,"limits":limits})
        })
        .collect()
}

#[cfg(test)]
#[path = "limits_test.rs"]
mod tests;
