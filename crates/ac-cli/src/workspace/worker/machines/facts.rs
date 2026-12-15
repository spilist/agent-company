//! What a host can tell about itself without a person: whether it can move to another network and
//! how it is powered, plus what its operator declared once. Only enumerated values leave the host:
//! no model, serial, battery, interface or network name, and no raw command output.
use super::rules::{Mobility, observed_mobility};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace::worker) enum Power {
    Ac,
    Battery,
}

/// Whether the operator's declaration was applied to this reading.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::workspace::worker) enum Intent {
    Absent,
    Applied,
    /// Written for another host, so a copied home directory passes nothing on, or unreadable.
    Ignored,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct Facts {
    pub observed_at: u64,
    /// What the hardware says; nothing a person writes changes it.
    pub mobility: Mobility,
    pub power: Option<Power>,
    pub charging: Option<bool>,
    pub intent: Intent,
    /// Declared, never observed: how the operator uses this machine.
    pub server: Option<bool>,
}

/// The one file an operator writes, `machine.json` beside the worker configuration (by default in
/// `~/.config/agent-company/`), naming the host it is for. Observation reads it and never writes
/// it, so a restart or a new reading keeps it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    host: String,
    #[serde(default)]
    server: Option<bool>,
}

/// Beside `worker-agents.json`, so a configuration moved by `AC_WORKER_AGENTS` moves it too.
fn declaration_path() -> Option<std::path::PathBuf> {
    let agents = super::seat::agents_path().ok()?;
    Some(agents.parent()?.join("machine.json"))
}

fn declared(path: Option<&Path>, host: &str) -> (Intent, Option<bool>) {
    let Some(path) = path else {
        return (Intent::Absent, None);
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Intent::Absent, None),
        Err(_) => return (Intent::Ignored, None),
    };
    match serde_json::from_str::<Declaration>(&text) {
        Ok(d) if d.host == host => (Intent::Applied, d.server),
        _ => (Intent::Ignored, None),
    }
}

/// One hardware reading: a system battery, the chassis, the power source and charging.
#[derive(Debug, PartialEq)]
struct Hardware {
    battery: bool,
    chassis: Mobility,
    power: Option<Power>,
    charging: Option<bool>,
}

impl Hardware {
    fn observe_battery(&mut self, charging: Option<bool>) {
        self.battery = true;
        // None < known idle < charging. One full battery cannot hide another charging.
        self.charging = self.charging.max(charging);
    }
}

/// SMBIOS chassis types: portable (8-11, 14, 30-32) or fixed (3-7, 13, 15-17, 23-25, 28, 29).
/// Others, such as 1 "Other" on a virtual machine, say nothing about moving.
fn chassis(code: &str) -> Mobility {
    match code.trim().parse::<u8>() {
        Ok(8..=11 | 14 | 30..=32) => Mobility::Portable,
        Ok(3..=7 | 13 | 15..=17 | 23..=25 | 28 | 29) => Mobility::Fixed,
        _ => Mobility::Unknown,
    }
}

/// Reads Linux sysfs under ROOT: a battery whose scope is `Device` powers a peripheral and is not
/// the machine's own.
fn linux(root: &Path) -> Hardware {
    let read = |path: &Path| fs::read_to_string(path).map(|s| s.trim().to_owned()).ok();
    let mut hardware = Hardware {
        battery: false,
        chassis: read(&root.join("class/dmi/id/chassis_type"))
            .map_or(Mobility::Unknown, |c| chassis(&c)),
        power: None,
        charging: None,
    };
    let Ok(supplies) = fs::read_dir(root.join("class/power_supply")) else {
        return hardware;
    };
    let mut online = false;
    let mut discharging = false;
    for supply in supplies.flatten().map(|e| e.path()) {
        let kind = read(&supply.join("type")).unwrap_or_default();
        if kind == "Battery" {
            if read(&supply.join("scope")).as_deref() == Some("Device") {
                continue;
            }
            let status = read(&supply.join("status"));
            discharging |= status.as_deref() == Some("Discharging");
            hardware.observe_battery(match status.as_deref() {
                Some("Charging") => Some(true),
                Some("Discharging" | "Full" | "Not charging") => Some(false),
                _ => None,
            });
        } else if read(&supply.join("online")).as_deref() == Some("1") {
            online = true;
        }
    }
    hardware.power = if online {
        Some(Power::Ac)
    } else if hardware.battery && discharging {
        Some(Power::Battery)
    } else {
        None
    };
    hardware
}

/// Parses `pmset -g batt`. Without an internal battery the chassis stays unknown: a Mac desktop and
/// a macOS virtual machine read alike, and only a battery says the machine moves.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn pmset(output: &str) -> Hardware {
    let mut lines = output.lines();
    let source = lines.next().unwrap_or_default();
    let power = if source.contains("'AC Power'") {
        Some(Power::Ac)
    } else if source.contains("'Battery Power'") || source.contains("'UPS Power'") {
        Some(Power::Battery)
    } else {
        None
    };
    let mut hardware = Hardware {
        battery: false,
        chassis: Mobility::Unknown,
        power,
        charging: None,
    };
    for line in lines.filter(|line| line.contains("InternalBattery")) {
        hardware.observe_battery(match line.split(';').nth(1).map(str::trim) {
            Some("charging" | "finishing charge") => Some(true),
            Some("discharging" | "charged" | "AC attached" | "not charging") => Some(false),
            _ => None,
        });
    }
    hardware
}

fn hardware() -> Hardware {
    #[cfg(target_os = "macos")]
    {
        match std::process::Command::new("/usr/bin/pmset")
            .args(["-g", "batt"])
            .output()
        {
            Ok(out) if out.status.success() => pmset(&String::from_utf8_lossy(&out.stdout)),
            _ => Hardware {
                battery: false,
                chassis: Mobility::Unknown,
                power: None,
                charging: None,
            },
        }
    }
    #[cfg(not(target_os = "macos"))]
    linux(Path::new("/sys"))
}

fn facts(hardware: Hardware, declared: (Intent, Option<bool>), at: u64) -> Facts {
    Facts {
        observed_at: at,
        mobility: observed_mobility(hardware.battery, hardware.chassis),
        power: hardware.power,
        charging: hardware.charging,
        intent: declared.0,
        server: declared.1,
    }
}

/// Reads this host as HOST, the name its Overlord roster gives it.
pub(in crate::workspace::worker) fn observe(host: &str, at: u64) -> Facts {
    facts(
        hardware(),
        declared(declaration_path().as_deref(), host),
        at,
    )
}

#[cfg(test)]
mod tests;
