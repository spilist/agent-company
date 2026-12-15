use super::*;
use std::fs;

fn supply(root: &Path, name: &str, files: &[(&str, &str)]) {
    let dir = root.join("class/power_supply").join(name);
    fs::create_dir_all(&dir).unwrap();
    for (file, value) in files {
        fs::write(dir.join(file), format!("{value}\n")).unwrap();
    }
}

fn chassis_type(root: &Path, code: &str) {
    fs::create_dir_all(root.join("class/dmi/id")).unwrap();
    fs::write(root.join("class/dmi/id/chassis_type"), format!("{code}\n")).unwrap();
}

#[test]
fn a_server_chassis_with_its_own_battery_charging_on_ac_is_portable() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    chassis_type(root, "17");
    supply(root, "AC", &[("type", "Mains"), ("online", "1")]);
    supply(
        root,
        "BAT0",
        &[
            ("type", "Battery"),
            ("scope", "System"),
            ("status", "Charging"),
        ],
    );
    // A wireless mouse's battery belongs to the mouse, not the machine.
    supply(
        root,
        "hidpp_battery_0",
        &[
            ("type", "Battery"),
            ("scope", "Device"),
            ("status", "Discharging"),
        ],
    );
    let read = facts(linux(root), (Intent::Applied, Some(true)), 7);
    assert_eq!(read.mobility, Mobility::Portable);
    assert_eq!(read.power, Some(Power::Ac));
    assert_eq!(read.charging, Some(true));
    assert_eq!(read.server, Some(true));
}

#[test]
fn a_desktop_reads_fixed_a_virtual_machine_unknown_and_a_peripheral_battery_changes_neither() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // A desktop: chassis 3 and no power supply at all.
    chassis_type(root, "3");
    assert_eq!(
        linux(root),
        Hardware {
            battery: false,
            chassis: Mobility::Fixed,
            power: None,
            charging: None
        }
    );
    supply(
        root,
        "hidpp_battery_0",
        &[
            ("type", "Battery"),
            ("scope", "Device"),
            ("status", "Discharging"),
        ],
    );
    assert_eq!(linux(root).chassis, Mobility::Fixed);
    assert!(!linux(root).battery);
    chassis_type(root, "1");
    assert_eq!(
        facts(linux(root), (Intent::Absent, None), 0).mobility,
        Mobility::Unknown
    );
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        facts(linux(empty.path()), (Intent::Absent, None), 0).mobility,
        Mobility::Unknown
    );
}

#[test]
fn a_laptop_on_battery_reads_battery_power_and_not_charging() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    chassis_type(root, "10");
    supply(root, "AC", &[("type", "Mains"), ("online", "0")]);
    supply(
        root,
        "BAT0",
        &[("type", "Battery"), ("status", "Discharging")],
    );
    let read = linux(root);
    assert_eq!(
        (read.battery, read.power, read.charging),
        (true, Some(Power::Battery), Some(false))
    );
    // A laptop chassis with its battery removed still moves.
    fs::remove_dir_all(root.join("class/power_supply/BAT0")).unwrap();
    assert_eq!(
        facts(linux(root), (Intent::Absent, None), 0).mobility,
        Mobility::Portable
    );
}

#[test]
fn chassis_codes_follow_smbios() {
    for code in ["8", "9", "10", "11", "14", "30", "31", "32"] {
        assert_eq!(chassis(code), Mobility::Portable, "{code}");
    }
    for code in [
        "3", "4", "5", "6", "7", "13", "15", "16", "17", "23", "24", "25", "28", "29",
    ] {
        assert_eq!(chassis(code), Mobility::Fixed, "{code}");
    }
    for code in ["0", "1", "2", "12", "33", "x", ""] {
        assert_eq!(chassis(code), Mobility::Unknown, "{code}");
    }
}

#[test]
fn pmset_reads_power_and_battery_without_keeping_its_identifiers() {
    let charging = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t87%; charging; 1:02 remaining present: true\n";
    assert_eq!(
        pmset(charging),
        Hardware {
            battery: true,
            chassis: Mobility::Unknown,
            power: Some(Power::Ac),
            charging: Some(true)
        }
    );
    let held = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t80%; AC attached; not charging present: true\n";
    assert_eq!(pmset(held).charging, Some(false));
    for (first, second) in [(held, charging), (charging, held)] {
        let next = second
            .lines()
            .nth(1)
            .unwrap()
            .replace("Battery-0", "Battery-1");
        assert_eq!(pmset(&format!("{first}{next}")).charging, Some(true));
    }
    let unplugged = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=4653155)\t64%; discharging; 3:10 remaining present: true\n";
    let read = facts(pmset(unplugged), (Intent::Absent, None), 0);
    assert_eq!(
        (read.mobility, read.power, read.charging),
        (Mobility::Portable, Some(Power::Battery), Some(false))
    );
    // A Mac desktop and a macOS virtual machine read alike, so no battery says nothing.
    let desktop = "Now drawing from 'AC Power'\n";
    assert_eq!(
        facts(pmset(desktop), (Intent::Absent, None), 0).mobility,
        Mobility::Unknown
    );
    assert_eq!(
        facts(pmset(""), (Intent::Absent, None), 0).mobility,
        Mobility::Unknown
    );
    let stored = serde_json::to_string(&facts(pmset(charging), (Intent::Absent, None), 0)).unwrap();
    assert!(!stored.contains("4653155") && !stored.contains("InternalBattery"));
}

#[test]
fn a_declaration_applies_only_to_the_host_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("machine.json");
    assert_eq!(declared(Some(&path), "laptop"), (Intent::Absent, None));
    fs::write(&path, r#"{"host":"laptop","server":true}"#).unwrap();
    assert_eq!(
        declared(Some(&path), "laptop"),
        (Intent::Applied, Some(true))
    );
    // A copied home directory passes nothing on.
    assert_eq!(
        declared(Some(&path), "new-machine"),
        (Intent::Ignored, None)
    );
    fs::write(&path, r#"{"host":"laptop","mobility":"fixed"}"#).unwrap();
    assert_eq!(declared(Some(&path), "laptop"), (Intent::Ignored, None));
}

#[test]
fn charging_reflects_all_internal_batteries_in_either_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    supply(root, "AC", &[("type", "Mains"), ("online", "1")]);
    for (first, second, expected) in [
        ("Unknown", "Unknown", None),
        ("Unknown", "Full", Some(false)),
        ("Full", "Charging", Some(true)),
        ("Charging", "Full", Some(true)),
    ] {
        for (name, status) in [("BAT0", first), ("BAT1", second)] {
            supply(root, name, &[("type", "Battery"), ("status", status)]);
        }
        let hardware = linux(root);
        assert_eq!(hardware.power, Some(Power::Ac));
        assert_eq!(hardware.charging, expected, "{first}, {second}");
    }
}
