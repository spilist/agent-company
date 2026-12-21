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
    use std::process::Command;
    let mut defaults = Vec::new();
    for family in ["-4", "-6"] {
        let routes = Command::new("/usr/bin/ip")
            .args(["-j", family, "route", "show", "default"])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| serde_json::from_slice::<Vec<Value>>(&out.stdout).ok());
        defaults.extend(routes.unwrap_or_else(|| vec![Value::Null]));
    }
    let output = Command::new("/usr/bin/busctl")
        .args([
            "--system",
            "--auto-start=no",
            "--timeout=3s",
            "--json=short",
            "call",
            "org.freedesktop.NetworkManager",
            "/org/freedesktop",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
        ])
        .output()
        .ok()?;
    output.status.success().then_some(())?;
    network_manager(&output.stdout, &defaults)
}

#[cfg(any(target_os = "linux", test))]
fn network_manager(bytes: &[u8], defaults: &[Value]) -> Option<Reading> {
    let reply: Value = serde_json::from_slice(bytes).ok()?;
    let objects = reply["data"][0].as_object()?;
    let manager =
        &objects.get("/org/freedesktop/NetworkManager")?["org.freedesktop.NetworkManager"];
    let number = |object: &Value, name: &str| {
        let property = &object[name];
        (property["type"] == "u").then_some(())?;
        property["data"].as_u64()
    };
    const NM_STATE_CONNECTED_GLOBAL: u64 = 70;
    const NM_DEVICE_STATE_ACTIVATED: u64 = 100;
    const NM_METERED_YES: u64 = 1;
    const NM_METERED_NO: u64 = 2;
    const NM_METERED_GUESS_YES: u64 = 3;
    let metered = |cost| matches!(cost, Some(NM_METERED_YES | NM_METERED_GUESS_YES));
    let primary = manager["PrimaryConnection"]["data"]
        .as_str()
        .filter(|p| *p != "/");
    let state = number(manager, "State");
    let cost = number(manager, "Metered");
    let mut covered = !defaults.is_empty();
    let mut observed = defaults.is_empty();
    let mut expensive = false;
    let mut down = false;
    for hop in defaults.iter().flat_map(|route| {
        route["nexthops"]
            .as_array()
            .filter(|hops| !hops.is_empty())
            .map_or_else(|| std::slice::from_ref(route), Vec::as_slice)
    }) {
        let Some(dev) = hop["dev"].as_str().filter(|s| !s.is_empty()) else {
            covered = false;
            continue;
        };
        let Some(device) = objects.values().find_map(|object| {
            let d = &object["org.freedesktop.NetworkManager.Device"];
            let interface = d["IpInterface"]["data"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| d["Interface"]["data"].as_str());
            (interface == Some(dev) && d["Managed"]["data"] == true).then_some(d)
        }) else {
            covered = false;
            continue;
        };
        observed = true;
        let current = primary.is_some() && device["ActiveConnection"]["data"].as_str() == primary;
        let active = number(device, "State");
        down |= active.is_some_and(|s| s != NM_DEVICE_STATE_ACTIVATED);
        expensive |= metered(number(device, "Metered")) || (current && metered(cost));
        covered &= current && active == Some(NM_DEVICE_STATE_ACTIVATED);
    }
    let satisfied = state == Some(NM_STATE_CONNECTED_GLOBAL);
    down |= observed && matches!(state, Some(10 | 20 | 30 | 40 | 50 | 60));
    let clear = covered && satisfied && cost == Some(NM_METERED_NO);
    if !(down || expensive || clear) {
        return None;
    }
    Some(Reading {
        satisfied: satisfied && !down,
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

pub(in crate::workspace::worker) fn hold(store: &Path) -> Option<Value> {
    #[cfg(target_os = "macos")]
    let mobility = Mobility::Unknown;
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
            check(
                dir.path(),
                false,
                mobility,
                network_manager(bytes, &[json!({"dev":"wlan0"})]),
            )
            .map(|v| v["reason"].clone())
        };
        let snapshot = |state, metered| {
            json!({"data":[{
                "/org/freedesktop/NetworkManager":{"org.freedesktop.NetworkManager":{
                    "State":{"type":"u","data":state},"Metered":{"type":"u","data":metered},
                    "PrimaryConnection":{"data":"/primary"}
                }},
                "/device":{"org.freedesktop.NetworkManager.Device":{
                    "Interface":{"data":"wlan0"}, "Managed":{"data":true},
                    "State":{"type":"u","data":100}, "ActiveConnection":{"data":"/primary"}
                }}
            }]})
            .to_string()
        };
        use Mobility::{Fixed, Portable, Unknown};
        let unmanaged = snapshot(20, 0).replace("true", "false");
        assert_eq!(reason(Fixed, unmanaged.as_bytes()), None);
        assert_eq!(
            reason(Portable, unmanaged.as_bytes()),
            Some(json!("unreadable"))
        );
        let changed = snapshot(70, 2).replacen("/primary", "/other", 1);
        assert_eq!(
            reason(Portable, changed.as_bytes()),
            Some(json!("unreadable"))
        );
        let mixed = |cost| {
            network_manager(
                snapshot(70, cost).as_bytes(),
                &[json!({"dev":"wlan0"}), json!({"nexthops":[{"dev":"eth0"}]})],
            )
        };
        assert!(mixed(1).unwrap().expensive);
        assert!(mixed(2).is_none());
        let partial = [Value::Null, json!({"nexthops":[{"dev":"wlan0"}]})];
        assert!(
            network_manager(snapshot(70, 1).as_bytes(), &partial)
                .unwrap()
                .expensive
        );
        assert!(network_manager(snapshot(70, 2).as_bytes(), &partial).is_none());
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
