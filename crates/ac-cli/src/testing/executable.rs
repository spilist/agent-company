use std::{path::Path, process::Command};

pub fn install(source: impl AsRef<Path>, target: &Path) {
    let copied = Command::new("cp")
        .arg(source.as_ref())
        .arg(target)
        .status()
        .unwrap();
    assert!(copied.success(), "cp to {}: {copied}", target.display());
}
