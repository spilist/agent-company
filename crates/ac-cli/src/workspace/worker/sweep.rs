use super::{client, credentials, generated, reclaim, slots};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

const TIMEOUT: u64 = 8;
const PREFIX: &str = "Worker ";

/// A prior view can rule out work, but never authorize a retract on its own.
pub(super) fn may_have_worker_rows(view: &Value) -> bool {
    view["conditions"].as_array().is_none_or(|rows| {
        rows.iter().any(|row| {
            row["subject"]
                .as_str()
                .is_none_or(|s| s.starts_with(PREFIX))
        })
    })
}

/// Standalone passes and the final resume check take a new snapshot.
pub(super) fn sweep_ended(endpoint: &str, starter: &Path, store: &Path) {
    let started = Instant::now();
    if let Ok(view) = client::json_call_timed(endpoint, starter, client::READINGS, None, TIMEOUT) {
        from_view(endpoint, starter, store, &view, started);
    }
}

/// One reporter has at most fifty subjects. The inventory never reuses a
/// generation, and a newer report invalidates the entire batch on the server.
pub(super) fn from_view(
    endpoint: &str,
    starter: &Path,
    store: &Path,
    view: &Value,
    started: Instant,
) {
    let Some(conditions) = view["conditions"].as_array() else {
        return;
    };
    clear_retained(store, conditions);
    if !may_have_worker_rows(view) {
        return;
    }
    let Ok(key) = fs::read_to_string(starter) else {
        return;
    };
    let Some((actor, _)) = key.split_once(':') else {
        return;
    };
    let Ok((Some(inventory), slots_data)) = slots::owners() else {
        return;
    };
    let mut rows = Vec::new();
    let mut limits = Vec::new();
    for row in conditions {
        let Some(rest) = row["subject"].as_str().and_then(|s| s.strip_prefix(PREFIX)) else {
            continue;
        };
        if let Some(name) = rest.strip_suffix(reclaim::LIMIT_SUFFIX) {
            if row["session"] != name {
                continue;
            }
            let Some((root, slot, stamp)) = row["summary"].as_str().and_then(reclaim::stamped)
            else {
                continue;
            };
            let Some(local) = slots_data.iter().find(|s| s.number == slot) else {
                continue;
            };
            if root == inventory
                && generated::claim_ended(stamp, local.generation, local.holder.is_some())
            {
                limits.push((name, row));
            }
            continue;
        }
        if row["session"] != actor.trim()
            || !reclaim::SUFFIXES
                .iter()
                .any(|suffix| rest.ends_with(suffix))
        {
            continue;
        }
        let Some((root, slot, stamp)) = row["summary"].as_str().and_then(reclaim::stamped) else {
            continue;
        };
        let Some(local) = slots_data.iter().find(|s| s.number == slot) else {
            continue;
        };
        if root == inventory
            && generated::claim_ended(stamp, local.generation, local.holder.is_some())
        {
            rows.push(row);
        }
    }
    let mut limits = limits.into_iter();
    let count = limits.len();
    sweep_calls(
        !rows.is_empty(),
        count,
        || remaining(started),
        |seconds| reclaim::retract(endpoint, starter, &rows, seconds),
        |_, seconds| {
            if let Some((name, row)) = limits.next() {
                clear_limit(endpoint, store, name, row, seconds);
            }
        },
    );
}

fn sweep_calls(
    rows: bool,
    limits: usize,
    mut remaining: impl FnMut() -> Option<u64>,
    mut retract: impl FnMut(u64),
    mut clear: impl FnMut(usize, u64),
) {
    if rows && let Some(seconds) = remaining() {
        retract(seconds);
    }
    for index in 0..limits {
        let Some(seconds) = remaining() else {
            break;
        };
        clear(index, seconds);
    }
}

fn remaining(started: Instant) -> Option<u64> {
    remaining_after(started.elapsed())
}

fn remaining_after(elapsed: std::time::Duration) -> Option<u64> {
    let left = std::time::Duration::from_secs(TIMEOUT)
        .checked_sub(elapsed)
        .filter(|left| !left.is_zero())?;
    Some(left.as_secs()).filter(|seconds| *seconds > 0)
}

fn marker_path(store: &Path, name: &str) -> Option<PathBuf> {
    Some(
        credentials::path(store, Some(name))
            .ok()?
            .with_extension("retained"),
    )
}

pub(super) fn retained_names(store: &Path) -> Vec<String> {
    let Some(dir) = credentials::path(store, Some("worker"))
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
    else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let name = name.strip_suffix(".retained")?.to_owned();
            credentials::path(store, Some(&name)).ok()?;
            Some(name)
        })
        .collect()
}

pub(super) fn has_retained(store: &Path) -> bool {
    !retained_names(store).is_empty()
}

fn discard(store: &Path, name: &str) {
    if let Ok(key) = credentials::path(store, Some(name))
        && fs::remove_file(&key).is_err()
        && key.exists()
    {
        return;
    }
    if let Some(marker) = marker_path(store, name) {
        let _ = fs::remove_file(marker);
    }
}

fn clear_retained(store: &Path, conditions: &[Value]) {
    for name in retained_names(store) {
        let subject = reclaim::limit_subject(&name);
        if conditions.iter().any(|row| row["subject"] == subject) {
            continue;
        }
        discard(store, &name);
    }
}

fn clear_limit(endpoint: &str, store: &Path, name: &str, row: &Value, seconds: u64) {
    let Ok(key) = credentials::path(store, Some(name)) else {
        return;
    };
    let Some(sequence) = row["report_sequence"].as_u64() else {
        return;
    };
    let Some(subject) = row["subject"].as_str() else {
        return;
    };
    let Some(marker) = marker_path(store, name) else {
        return;
    };
    if fs::write(&marker, b"").is_err() {
        return;
    }
    let key_id = format!(
        "limit-clear-{}",
        crate::storage::digest(format!("{name}:{sequence}").as_bytes())
    );
    let request = serde_json::json!({"key":key_id,"command":{
        "operation":"retract","subjects":[subject],"report_sequence":sequence
    }});
    if client::json_call_timed(endpoint, &key, "commands", Some(&request), seconds).is_ok() {
        discard(store, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_budget_is_recomputed_for_every_network_call() {
        let mut budget = [Some(8), Some(5), Some(2), None].into_iter();
        let mut retracted = Vec::new();
        let mut cleared = Vec::new();
        sweep_calls(
            true,
            3,
            || budget.next().unwrap(),
            |seconds| retracted.push(seconds),
            |index, seconds| cleared.push((index, seconds)),
        );
        assert_eq!(retracted, [8]);
        assert_eq!(cleared, [(0, 5), (1, 2)]);
    }

    #[test]
    fn sweep_remaining_budget_rounds_down_and_stops() {
        assert_eq!(remaining_after(std::time::Duration::ZERO), Some(8));
        assert_eq!(
            remaining_after(std::time::Duration::from_millis(500)),
            Some(7)
        );
        assert_eq!(
            remaining_after(std::time::Duration::from_millis(1500)),
            Some(6)
        );
        assert_eq!(remaining_after(std::time::Duration::from_secs(7)), Some(1));
        assert_eq!(
            remaining_after(std::time::Duration::from_millis(7500)),
            None
        );
        assert_eq!(remaining_after(std::time::Duration::from_secs(8)), None);
    }
    #[test]
    fn a_lost_retract_reply_keeps_the_worker_marker_for_the_next_sweep() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path();
        let credentials_dir = store.join("credentials");
        fs::create_dir_all(&credentials_dir).unwrap();
        let key = credentials_dir.join("w5.key");
        fs::write(&key, "w5:secret").unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((_stream, _)) = listener.accept() {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        });
        let row = serde_json::json!({"report_sequence":1,"subject":"Worker w5 free limit"});
        clear_limit(
            &format!("http://{address}/agent-company"),
            store,
            "w5",
            &row,
            1,
        );
        let marker = marker_path(store, "w5").unwrap();
        assert!(key.exists(), "timeout leaves the credential for retry");
        assert!(marker.exists(), "timeout leaves the retained marker");
        clear_retained(store, std::slice::from_ref(&row));
        assert!(key.exists(), "a present row keeps the marker");
        clear_retained(store, &[]);
        assert!(
            !key.exists(),
            "an absent row removes the ended worker credential"
        );
        assert!(
            !marker.exists(),
            "the marker is removed with the credential"
        );
    }
    #[test]
    fn an_unwritable_marker_blocks_the_retract_and_keeps_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path();
        let credentials_dir = store.join("credentials");
        fs::create_dir_all(&credentials_dir).unwrap();
        let key = credentials_dir.join("w5.key");
        fs::write(&key, "w5:secret").unwrap();
        fs::create_dir(credentials_dir.join("w5.retained")).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let row = serde_json::json!({"report_sequence":1,"subject":"Worker w5 free limit"});
        clear_limit(
            &format!("http://{address}/agent-company"),
            store,
            "w5",
            &row,
            1,
        );
        assert!(
            matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
            "no retract is sent when the marker cannot be written"
        );
        assert!(
            key.exists(),
            "the worker credential remains for the next sweep"
        );
    }
}
