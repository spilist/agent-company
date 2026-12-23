use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

pub fn install(source: impl AsRef<Path>, target: &Path) {
    let copied = Command::new("cp")
        .arg(source.as_ref())
        .arg(target)
        .status()
        .unwrap();
    assert!(copied.success(), "cp to {}: {copied}", target.display());
}

pub fn script(path: impl AsRef<Path>, body: impl AsRef<[u8]>) {
    let path = path.as_ref();
    let mut writer = Command::new("tee")
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    writer
        .stdin
        .take()
        .unwrap()
        .write_all(body.as_ref())
        .unwrap();
    let written = writer.wait().unwrap();
    assert!(written.success(), "tee to {}: {written}", path.display());
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
