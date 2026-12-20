//! A new default-path monitor per decision. No observation survives a boundary.
use super::rules::{Mobility, PeerNetwork, peer_network};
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

#[cfg(target_os = "linux")]
fn observe() -> Option<Reading> {
    // One local snapshot of the primary connection. Never activate a missing daemon.
    let output = std::process::Command::new("/usr/bin/busctl")
        .args([
            "--system",
            "--auto-start=no",
            "--timeout=3s",
            "--json=short",
            "call",
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.DBus.Properties",
            "GetAll",
            "s",
            "org.freedesktop.NetworkManager",
        ])
        .output()
        .ok()?;
    output.status.success().then_some(())?;
    network_manager(&output.stdout)
}

#[cfg(any(target_os = "linux", test))]
fn network_manager(bytes: &[u8]) -> Option<Reading> {
    let reply: Value = serde_json::from_slice(bytes).ok()?;
    let properties = &reply["data"][0];
    let number = |name: &str| {
        let property = &properties[name];
        (property["type"] == "u").then_some(())?;
        property["data"].as_u64()
    };
    // NM_METERED_YES / GUESS_YES are restrictions. GUESS_NO is not clearance.
    let state = number("State");
    let expensive = match number("Metered") {
        Some(1 | 3) => true,
        Some(2) => false,
        // Missing cost cannot erase a known offline, local or site-only path.
        _ if matches!(state, Some(10 | 20 | 30 | 40 | 50 | 60)) => false,
        _ => return None,
    };
    Some(Reading {
        satisfied: state == Some(70), // NM_STATE_CONNECTED_GLOBAL
        expensive,
        constrained: false,
    })
}

fn check(
    store: &Path,
    native: bool,
    mobility: Mobility,
    reading: Option<Reading>,
) -> Option<Value> {
    // Check last so a restriction added while awaiting the callback wins too.
    let restricted = !matches!(fs::symlink_metadata(store.join("network-hold")),
        Err(error) if error.kind() == ErrorKind::NotFound);
    let reason = peer_network(
        restricted,
        native,
        mobility,
        reading.is_some(),
        reading.as_ref().is_some_and(|p| p.satisfied),
        reading.as_ref().is_some_and(|p| p.expensive),
        reading.as_ref().is_some_and(|p| p.constrained),
    );
    if reason == PeerNetwork::Allow {
        return None;
    }
    Some(json!({"act":"network_hold","reason":reason,
        "resume":"Remove network-hold when safe. Retry with a fresh unrestricted path (Linux portable peers need NetworkManager globally connected and explicitly unmetered)."}))
}

pub(in crate::workspace::worker) fn before_start(record: &Value) -> super::Result<Option<Value>> {
    if record["peer"] != true {
        return Ok(None);
    }
    let store = record["peer_store"].as_str().ok_or("Missing peer store")?;
    Ok(hold(Path::new(store)))
}

pub(super) fn hold(store: &Path) -> Option<Value> {
    #[cfg(target_os = "macos")]
    let mobility = Mobility::Unknown; // All Macs require a fresh path.
    #[cfg(not(target_os = "macos"))]
    let mobility = super::facts::mobility_now();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let reading = observe();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let reading = None;
    check(store, cfg!(target_os = "macos"), mobility, reading)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_reconnect_needs_positive_clearance() {
        let dir = tempfile::tempdir().unwrap();
        let reason = |mobility, bytes: &[u8]| {
            check(dir.path(), false, mobility, network_manager(bytes)).map(|v| v["reason"].clone())
        };
        let snapshot = |state, metered| {
            json!({"data":[{
                "State":{"type":"u","data":state},"Metered":{"type":"u","data":metered}
            }]})
            .to_string()
        };
        use Mobility::{Fixed, Portable, Unknown};
        assert_eq!(reason(Fixed, b""), None);
        for (host, cost) in [(Fixed, 0), (Unknown, 4)] {
            assert_eq!(
                reason(host, snapshot(20, cost).as_bytes()),
                Some(json!("unavailable"))
            );
        }
        for bytes in ["", "{", &snapshot(70, 0), &snapshot(70, 4)] {
            assert_eq!(
                reason(Portable, bytes.as_bytes()),
                Some(json!("unreadable"))
            );
        }
        assert_eq!(
            reason(Unknown, snapshot(70, 1).as_bytes()),
            Some(json!("expensive"))
        );
        assert_eq!(
            reason(Portable, snapshot(70, 3).as_bytes()),
            Some(json!("expensive"))
        );
        assert_eq!(
            reason(Portable, snapshot(60, 2).as_bytes()),
            Some(json!("unavailable"))
        );
        assert_eq!(reason(Portable, snapshot(70, 2).as_bytes()), None);
    }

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
            assert!(check(store, true, Mobility::Unknown, Some(clear())).is_none());
            assert_eq!(
                check(store, true, Mobility::Unknown, reading).unwrap()["reason"],
                reason
            );
        }
        let marker = store.join("network-hold");
        std::os::unix::fs::symlink("missing", &marker).unwrap();
        for reading in [Some(clear()), None] {
            assert_eq!(
                check(store, true, Mobility::Unknown, reading).unwrap()["reason"],
                "manual"
            );
        }
        fs::remove_file(marker).unwrap();
        assert!(check(store, true, Mobility::Unknown, Some(clear())).is_none());
    }
}
