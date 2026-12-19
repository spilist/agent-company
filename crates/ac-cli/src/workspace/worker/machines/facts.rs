//! What a host can tell about itself without a person: whether it can move to another network and
//! how it is powered, plus what its operator declared once. Only enumerated values leave the host:
//! no model, serial, battery, interface or network name, and no raw command output.
use super::rules::{Mobility, chassis_mobility, observed_mobility};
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
    /// One-minute load average divided by CPU count, in thousandths; absent on older peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_per_mille: Option<u64>,
    /// Online CPU count used to normalize `load_per_mille`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpus: Option<u32>,
    /// Operating system family observed on this host; absent on older peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
}

impl Facts {
    /// True only for a fresh reading whose normalized load exceeds twice the CPU capacity.
    /// Absent, stale or future-skewed readings stay unknown and never block a start.
    pub(in crate::workspace::worker) fn overloaded(&self, now: u64) -> bool {
        let (Some(load), Some(_)) = (self.load_per_mille, self.cpus) else {
            return false;
        };
        let age = now.saturating_sub(self.observed_at);
        let ahead = self.observed_at.saturating_sub(now);
        crate::workspace::worker::generated::load_fresh(age, ahead)
            && !crate::workspace::worker::generated::load_admits(load)
    }
}

/// Parses the first field of `/proc/loadavg` into hundredths and divides by CPU count into
/// thousandths of one CPU. Malformed or zero-CPU input stays unknown.
pub(super) fn load_per_mille(loadavg: &str, cpus: Option<u32>) -> Option<u64> {
    let field = loadavg.split_whitespace().next()?;
    let (whole, fraction) = field.split_once('.').unwrap_or((field, ""));
    let whole: u64 = whole.parse().ok()?;
    let mut fraction = fraction.chars().take(2).collect::<String>();
    while fraction.len() < 2 {
        fraction.push('0');
    }
    let fraction: u64 = fraction.parse().ok()?;
    let hundredths = whole.checked_mul(100)?.checked_add(fraction)?;
    let cpus = cpus.filter(|n| *n > 0)?;
    Some(hundredths.saturating_mul(10) / u64::from(cpus))
}

fn current_load() -> (Option<u64>, Option<u32>) {
    #[cfg(target_os = "linux")]
    {
        let cpus = std::thread::available_parallelism()
            .ok()
            .and_then(|n| u32::try_from(n.get()).ok());
        let path = std::env::var_os("AC_WORKER_LOADAVG_FILE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("/proc/loadavg"));
        let text = fs::read_to_string(path).ok();
        (text.as_deref().and_then(|t| load_per_mille(t, cpus)), cpus)
    }
    #[cfg(not(target_os = "linux"))]
    {
        (None, None)
    }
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

fn chassis(code: &str) -> Mobility {
    code.trim()
        .parse::<u8>()
        .map_or(Mobility::Unknown, |c| chassis_mobility(c.into()))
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
        load_per_mille: None,
        cpus: None,
        os: None,
    }
}

/// Reads this host as HOST, the name its Overlord roster gives it.
pub(in crate::workspace::worker) fn observe(host: &str, at: u64) -> Facts {
    let mut observed = facts(
        hardware(),
        declared(declaration_path().as_deref(), host),
        at,
    );
    let (load_per_mille, cpus) = current_load();
    observed.load_per_mille = load_per_mille;
    observed.cpus = cpus;
    observed.os = Some(std::env::consts::OS.to_owned());
    observed
}

pub(super) fn overloaded_reading(load: Option<u64>) -> bool {
    load.is_some_and(|value| !crate::workspace::worker::generated::load_admits(value))
}

/// This host's current normalized load, allowed unless fresh load exceeds twice its CPUs.
pub(in crate::workspace::worker) fn overloaded_now() -> bool {
    overloaded_reading(current_load().0)
}

#[cfg(test)]
mod tests;
