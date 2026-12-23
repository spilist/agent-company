use super::{Result, atomic, items::Item};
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

fn listed<'a>(rows: &'a Value, invalid: &mut bool) -> Result<BTreeSet<&'a str>> {
    let mut names = BTreeSet::new();
    for row in rows.as_array().ok_or("missing mutant registry")? {
        let name = row["mutant"].as_str().filter(|name| !name.is_empty());
        let reason = row["reason"].as_str();
        if let (Some(name), true) = (name, reason.is_some_and(|text| !text.trim().is_empty())) {
            names.insert(name);
        } else {
            *invalid = true;
            eprintln!("invalid registry row: {row}");
        }
    }
    Ok(names)
}

pub(super) fn narrow(data: &mut Value, items: &[Item]) {
    let names: BTreeSet<_> = items.iter().map(|item| item.name.as_str()).collect();
    for key in ["survivors", "invalid"] {
        if let Some(rows) = data[key].as_array_mut() {
            rows.retain(|row| {
                row["mutant"]
                    .as_str()
                    .is_none_or(|name| names.contains(name))
            });
        }
    }
}

pub(super) fn publish(
    report: Option<&Path>,
    observe: Option<&Path>,
    mut summary: Value,
    data: &Value,
    survivors: &[String],
    review: Value,
) -> Result<bool> {
    let mut invalid = false;
    let allowed = listed(&data["survivors"], &mut invalid)?;
    let none = json!([]);
    let known = listed(data.get("invalid").unwrap_or(&none), &mut invalid)?;
    let names: BTreeSet<_> = survivors.iter().map(String::as_str).collect();
    let unregistered = names.difference(&allowed).count();
    let rows = summary["invalid"].take();
    let rows = rows.as_array().map_or(&[][..], Vec::as_slice);
    let broken: BTreeSet<_> = rows.iter().filter_map(|row| row["name"].as_str()).collect();
    for row in rows {
        if !row["name"]
            .as_str()
            .is_some_and(|name| known.contains(name))
        {
            eprintln!("unlisted mutant that does not compile: {row}");
            summary["errors"]
                .as_array_mut()
                .ok_or("missing errors")?
                .push(row.clone());
        }
    }
    summary["invalid"] = rows.into();
    let stale: Vec<_> = allowed
        .difference(&names)
        .chain(known.difference(&broken))
        .collect();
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
