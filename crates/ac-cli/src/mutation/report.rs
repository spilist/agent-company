use super::{Result, atomic};
use serde_json::{Value, json};
use sha2_10::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};

fn reading(subject: &str, attention: bool, summary: String) -> Value {
    json!({"subject":subject.chars().take(120).collect::<String>(),"level":if attention{"attention"}else{"ok"},"summary":summary})
}

fn save(path: &Path, value: &Value) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    atomic(path, &bytes)
}

pub(super) fn publish(
    report: Option<&Path>,
    observe: Option<&Path>,
    mut summary: Value,
    data: &Value,
    survivors: &[String],
    review: Value,
) -> Result<bool> {
    let mut allowed = BTreeSet::new();
    let mut invalid = false;
    for item in data["survivors"]
        .as_array()
        .ok_or("missing survivor registry")?
    {
        if let Some(name) = item["mutant"].as_str().filter(|n| !n.is_empty())
            && item["reason"]
                .as_str()
                .is_some_and(|r| !r.trim().is_empty())
        {
            allowed.insert(name);
        } else {
            invalid = true;
            eprintln!("invalid registry row: {item}");
        }
    }
    let names: BTreeSet<_> = survivors.iter().map(String::as_str).collect();
    let unregistered = names.difference(&allowed).count();
    let stale: Vec<_> = allowed.difference(&names).collect();
    if !stale.is_empty() {
        eprintln!("stale registry rows: {stale:?}")
    }
    let expected = &summary["expected_count"];
    let attempted = &summary["attempted"];
    let failed = crate::docs::mutation_failed(
        invalid,
        unregistered > 0,
        !stale.is_empty(),
        expected != attempted,
        expected == 0,
        summary["errors"] != json!([]),
    );
    let mut readings = vec![
        reading(
            "mutation survivors",
            !survivors.is_empty(),
            format!(
                "{} surviving of {attempted} mutants ({expected} enumerated).",
                survivors.len()
            ),
        ),
        reading(
            "mutation survivors listed",
            unregistered > 0,
            format!("{unregistered} unregistered survivors."),
        ),
        reading(
            "mutation report",
            failed,
            format!(
                "Attempted {attempted} of {expected} enumerated mutants.{}",
                if failed {
                    " Check failed. See mutation-report.json and service log."
                } else {
                    ""
                }
            ),
        ),
        review,
    ];
    for name in survivors.iter().take(46) {
        readings.push(reading(
            &format!("mutant survivor: {name}"),
            true,
            if allowed.contains(name.as_str()) {
                "Registered."
            } else {
                "Unlisted."
            }
            .into(),
        ));
    }
    if survivors.len() > 46 {
        readings.truncate(49);
        readings.push(reading(
            "mutation survivors overflow",
            true,
            "Overflow beyond 50 subjects.".into(),
        ));
    }
    if let Some(path) = report {
        summary["sha256"] =
            format!("{:x}", Sha256::digest(serde_json::to_vec_pretty(&summary)?)).into();
        save(path, &summary)?;
    }
    if let Some(path) = observe {
        let mut key = [0; 16];
        getrandom::fill(&mut key).map_err(|_| "cannot mint run ID")?;
        save(
            path,
            &json!({"key":format!("mutation-{:032x}",u128::from_be_bytes(key)),"command":{"operation":"observe","valid_seconds":86400,"readings":readings}}),
        )?;
    }
    Ok(!failed)
}
