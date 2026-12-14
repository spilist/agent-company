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

pub fn fixture_binary() -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/xtask/debug/landing-fixture")
        .canonicalize()
        .expect("build fixtures with cargo xtask rust-test");
    let file = path.metadata().unwrap();
    assert!(file.is_file() && file.permissions().mode() & 0o111 != 0);
    path
}

pub fn fixture(path: &std::path::Path, kind: &str) {
    let name = path.file_name().unwrap().to_str().unwrap();
    std::fs::write(path.with_file_name(format!("{name}.fixture")), kind).unwrap();
    if !path.is_symlink() {
        std::os::unix::fs::symlink(fixture_binary(), path).unwrap();
    }
}
