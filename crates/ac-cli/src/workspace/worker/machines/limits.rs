//! Per-host CLI limit readings for the usage report. The device set is the union of the local
//! survey, its peer list and every imported peer survey, so a missing local file never hides a
//! remote device. Tokens are observed only where session logs are read; this module carries no
//! token numbers.
use super::{LOCAL, PEERS, Survey, load, rules};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

fn limit(cli: &str, reading: &super::Reading, since: u64, now: u64) -> Value {
    match &reading.quota {
        Some(q) => {
            let fresh = q.fresh(now);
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

/// Every known device in stable host order, with the unnamed local row first when no survey
/// names this machine.
pub(in crate::workspace) fn hosts(root: &Path, since: u64, now: u64) -> Vec<Value> {
    let local: Option<(Survey, Vec<String>)> = load(root, LOCAL);
    let imported: BTreeMap<String, Survey> = load(root, PEERS).unwrap_or_default();
    let mut entries: BTreeMap<String, (bool, Option<Survey>)> = BTreeMap::new();
    if let Some((survey, peers)) = local {
        let host = survey.host.clone();
        entries.insert(host.clone(), (true, Some(survey)));
        for peer in peers {
            if peer != host && !peer.is_empty() {
                entries.entry(peer).or_insert((false, None));
            }
        }
    }
    for (name, survey) in imported {
        if name.is_empty() {
            continue;
        }
        let local = entries.get(&name).is_some_and(|(local, _)| *local);
        if local {
            continue;
        }
        if name == survey.host {
            entries.insert(name, (false, Some(survey)));
        } else {
            entries.entry(name).or_insert((false, None));
        }
    }
    let mut rows: Vec<Value> = entries
        .into_iter()
        .map(|(host, (local, survey))| {
            let checked_at = survey.as_ref().map(|s| s.checked_at);
            let fresh = checked_at.is_some_and(|t| rules::reading_fresh(t, now, None));
            let limits: Vec<Value> = survey
                .as_ref()
                .map(|s| {
                    s.agents
                        .iter()
                        .map(|(cli, reading)| limit(cli, reading, since, now))
                        .collect()
                })
                .unwrap_or_default();
            json!({"host": host, "local": local, "checked_at": checked_at, "fresh": fresh, "limits": limits})
        })
        .collect();
    if !rows.iter().any(|row| row["local"] == true) {
        rows.insert(
            0,
            json!({"host": Value::Null, "local": true, "checked_at": Value::Null, "fresh": false, "limits": []}),
        );
    } else {
        rows.sort_by_key(|row| row["local"] != true);
    }
    rows
}
