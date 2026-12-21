//! A new default-path monitor per decision. No observation survives a boundary.
use super::rules::{PeerNetwork, peer_network};
use serde_json::{Value, json};
use std::{fs, io::ErrorKind, path::Path};

struct Reading {
    satisfied: bool,
    expensive: bool,
    constrained: bool,
}

#[cfg(target_os = "macos")]
fn observe() -> Option<Reading> {
    use macstate_sys::nwpath::{PathStatus, snapshot};
    let path = snapshot(std::time::Duration::from_secs(3))?;
    Some(Reading {
        satisfied: path.status == PathStatus::Satisfied,
        expensive: path.expensive,
        constrained: path.constrained,
    })
}

fn check(store: &Path, native: bool, reading: Option<Reading>) -> Option<Value> {
    // Check last so a restriction added while awaiting the callback wins too.
    let restricted = !matches!(fs::symlink_metadata(store.join("network-hold")),
        Err(error) if error.kind() == ErrorKind::NotFound);
    let reason = peer_network(
        restricted,
        native,
        reading.is_some(),
        reading.as_ref().is_some_and(|p| p.satisfied),
        reading.as_ref().is_some_and(|p| p.expensive),
        reading.as_ref().is_some_and(|p| p.constrained),
    );
    if reason == PeerNetwork::Allow {
        return None;
    }
    Some(json!({"act":"network_hold","reason":reason,
        "resume":"Next tick with network-hold absent and, on macOS, a fresh satisfied path that is neither expensive nor constrained"}))
}

pub(in crate::workspace::worker) fn before_start(record: &Value) -> super::Result<Option<Value>> {
    if record["peer"] != true {
        return Ok(None);
    }
    let store = record["peer_store"].as_str().ok_or("Missing peer store")?;
    Ok(hold(Path::new(store)))
}

pub(in crate::workspace::worker) fn hold(store: &Path) -> Option<Value> {
    #[cfg(target_os = "macos")]
    let reading = observe();
    #[cfg(not(target_os = "macos"))]
    let reading = None;
    check(store, cfg!(target_os = "macos"), reading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_reading_never_authorizes_the_next_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path();
        let clear = || Reading {
            satisfied: true,
            expensive: false,
            constrained: false,
        };
        for (reading, reason) in [
            (
                Some(Reading {
                    expensive: true,
                    ..clear()
                }),
                "expensive",
            ),
            (
                Some(Reading {
                    constrained: true,
                    ..clear()
                }),
                "constrained",
            ),
            (
                Some(Reading {
                    satisfied: false,
                    ..clear()
                }),
                "unavailable",
            ),
            (None, "unreadable"),
        ] {
            assert!(check(store, true, Some(clear())).is_none());
            assert_eq!(check(store, true, reading).unwrap()["reason"], reason);
        }
        let marker = store.join("network-hold");
        std::os::unix::fs::symlink("missing", &marker).unwrap();
        for reading in [Some(clear()), None] {
            assert_eq!(check(store, true, reading).unwrap()["reason"], "manual");
        }
        fs::remove_file(marker).unwrap();
        assert!(check(store, true, Some(clear())).is_none());
    }
}
