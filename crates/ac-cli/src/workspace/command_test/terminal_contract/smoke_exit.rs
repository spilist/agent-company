use super::*;

#[test]
fn terminal_smoke_configuration_mismatch_exits_one_not_two() {
    let world = World::new();
    let missing = world._directory.path().join("private-name/workspace.env");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "terminal-smoke", &world.endpoint])
        .arg("--settings")
        .arg(&missing)
        .arg("--overlord-config")
        .arg(&world.overlord)
        .arg("--allow-http")
        .output()
        .unwrap();
    World::assert_code(&output, 1);
    let text = World::text(&output);
    assert!(
        text.contains("terminal settings: file is missing"),
        "{text}"
    );
    assert!(!text.contains("private-name"), "{text}");
    let private = world._directory.path().join("private-host-dir");
    fs::create_dir(&private).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "terminal-smoke", &world.endpoint])
        .arg("--settings")
        .arg(&world.settings)
        .arg("--overlord-config")
        .arg(&private)
        .arg("--allow-http")
        .output()
        .unwrap();
    World::assert_code(&output, 2);
    let text = World::text(&output);
    assert!(
        text.contains("Overlord hosts.env: could not be read"),
        "{text}"
    );
    assert!(!text.contains("private-host-dir"), "{text}");
}
