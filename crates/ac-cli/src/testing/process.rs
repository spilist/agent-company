use serde_json::Value;
use std::process::Output;

pub fn json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

pub const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/xtask/debug/landing-fixture"
);

pub fn fixture(path: &std::path::Path, kind: &str) {
    let name = path.file_name().unwrap().to_str().unwrap();
    std::fs::write(path.with_file_name(format!("{name}.fixture")), kind).unwrap();
    if !path.is_symlink() {
        std::os::unix::fs::symlink(FIXTURE, path).unwrap();
    }
}
