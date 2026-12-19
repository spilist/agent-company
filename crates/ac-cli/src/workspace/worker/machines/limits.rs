//! Commander-only display. A shared subscription has no verified host or CLI.
use super::{BTreeMap, Path, now, readings, rotation, rules};
use serde_json::{Value, json};

pub(crate) fn panel(root: &Path, snapshot: &Value) -> Value {
    let at = now();
    let (local, peers) = readings(root);
    let mut surveys = Vec::new();
    for survey in local.iter().chain(peers.values().flatten()) {
        for (cli, reading) in &survey.agents {
            if let Some(q) = &reading.quota {
                surveys.push(json!({
                    "host": survey.host, "checked_at": survey.checked_at, "cli": cli,
                    "quota": q, "fresh": q.fresh(at) && rules::reading_fresh(survey.checked_at, at, None)
                }));
            }
        }
    }
    let ledger = crate::storage::read_database(&root.join("usage.sqlite3"))
        .and_then(|db| {
            db.busy_timeout(std::time::Duration::ZERO)?;
            Ok(db)
        })
        .ok();
    json!({"updated_at":snapshot["updated_at"].as_u64().unwrap_or_default(),
           "accounts":accounts(snapshot, at, ledger.as_ref()), "surveys":surveys})
}

// Provider labels may come from arbitrary remote text. Keep known periods and
// distinguish unfamiliar buckets by position without forwarding private names.
fn period(label: &str, index: usize) -> String {
    let duration = |s: &str| {
        s.strip_suffix('m')
            .is_some_and(|n| n.parse::<u32>().is_ok())
    };
    match label {
        "5h"
        | "7d"
        | "month"
        | "weekly"
        | "window"
        | "primary"
        | "secondary"
        | "Spark 5h"
        | "Spark 7d"
        | "GPT-5.3-Codex-Spark 5h"
        | "GPT-5.3-Codex-Spark 7d" => label.into(),
        s if duration(s) => s.into(),
        _ => {
            let suffix = label.split_whitespace().next_back().unwrap_or("");
            let suffix = if matches!(suffix, "5h" | "7d") || duration(suffix) {
                suffix
            } else {
                ""
            };
            format!("Limit {} {suffix}", index + 1).trim_end().into()
        }
    }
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
            let mut failures = Vec::new();
            let mut best = None;
            for (source, a) in rows {
                let updated = a["updated_at"].as_u64().unwrap_or_default();
                let valid = rotation::observed(a, at).is_some();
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
                        json!({"label":period(w["label"].as_str()?,i),"remaining":remaining,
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

#[test]
fn display_keeps_unique_subscriptions_and_failure_without_private_fields() {
    let at = 90_000_000;
    let row = |id: &str, t: u64| {
        json!({"id":id,"provider":"codex","updated_at":t,
        "windows":[{"label":"private 5h","remaining":52,"private":true}],"private":"private"})
    };
    for worker in super::WORKERS {
        let mut account = row("private", at);
        account["provider"] = json!(worker.provider);
        let rows = accounts(&json!({"accounts":[account]}), at, None);
        assert_eq!(rows[0]["provider"], worker.provider);
    }
    let mut unknown = row("private-c", at + 1);
    unknown["provider"] = json!("private");
    let mut failed = row("private-a", at);
    failed["error"] = json!("private");
    let mut expired = row("private-e", at);
    expired["windows"][0]["resets_at"] = json!(at / 1000);
    let got = accounts(
        &json!({"accounts":[failed,row("private-c",at),row("private-d",at+120001),expired],
        "shared_accounts":[unknown,row("private-a",at-86400000),row("private-b",at-1260000),row("private-c",at-1)]}),
        at,
        None,
    );
    assert_eq!(got.len(), 5);
    assert!(!json!(got).to_string().contains("private"));
    assert_eq!(got[0]["error"], "Local collection failed");
    assert_eq!(got[2]["source"], "Local");
    assert_eq!(got[2]["windows"][0]["label"], "Limit 1 5h");
    assert_eq!(
        got.iter().map(|r| r["current"] == true).collect::<Vec<_>>(),
        [false, false, true, false, false]
    );
}
