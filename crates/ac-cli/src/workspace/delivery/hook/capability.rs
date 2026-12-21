use crate::{storage, workspace::reply_config::folder};
use std::{
    fs,
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) const CAPABILITY: &str = "workspace-reply-resolve-v2";

pub(super) fn escape_identity(path: &std::ffi::OsStr) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    std::env::split_paths(path).find_map(|dir| {
        let file = dir.join("ac");
        let meta = fs::metadata(&file).ok()?;
        (meta.is_file() && meta.mode() & 0o111 != 0).then(|| {
            format!(
                "{} {} {} {} {} {}",
                file.display(),
                meta.len(),
                meta.ino(),
                meta.mtime(),
                meta.mtime_nsec(),
                meta.ctime_nsec()
            )
        })
    })
}

pub(super) fn escape_available() -> bool {
    let known = std::env::var_os("PATH")
        .and_then(|path| escape_identity(&path))
        .zip(folder("capability"))
        .map(|(identity, dir)| {
            let key = format!("{CAPABILITY} {identity}");
            (dir.join(storage::digest(key.as_bytes())), dir)
        });
    if known.as_ref().is_some_and(|(file, _)| file.exists()) {
        return true;
    }
    let answer = probe_escape();
    if let (true, Some((file, dir))) = (answer, known) {
        let _ = storage::create_directory(&dir)
            .and_then(|()| fs::write(file, format!("{CAPABILITY}\n")));
    }
    answer
}

fn probe_escape() -> bool {
    let Ok(mut child) = Command::new("ac")
        .args(["workspace", "hook-capabilities"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut text = String::new();
                return status.success()
                    && child.stdout.take().is_some_and(|mut output| {
                        output.read_to_string(&mut text).is_ok()
                            && text.trim() == CAPABILITY
                    });
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_remembered_capability_follows_the_ac_a_command_would_start() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let (first, second) = (temp.path().join("first"), temp.path().join("second"));
        for dir in [&first, &second] {
            fs::create_dir(dir).unwrap();
        }
        let path = std::env::join_paths([&first, &second]).unwrap();
        assert_eq!(escape_identity(&path), None, "no ac on the path");
        let write = |dir: &Path, body: &str, mode: u32| {
            let file = dir.join("ac");
            fs::write(&file, body).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        };
        write(&first, "not executable", 0o644);
        write(&second, "first", 0o755);
        let later = escape_identity(&path).unwrap();
        assert!(later.starts_with(&second.display().to_string()), "{later}");
        write(&first, "changed", 0o755);
        let earlier = escape_identity(&path).unwrap();
        assert!(
            earlier.starts_with(&first.display().to_string()),
            "{earlier}"
        );
        assert_ne!(earlier, later);
        std::thread::sleep(Duration::from_millis(20));
        write(&first, "changed", 0o755);
        assert_ne!(
            escape_identity(&path).unwrap(),
            earlier,
            "an upgraded program is asked again"
        );
    }
}
