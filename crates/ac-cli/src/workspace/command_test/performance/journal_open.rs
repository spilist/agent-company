use std::{fs, path::Path, process::Command};

pub(super) fn open(pid: u32, journal: &Path) -> bool {
    if cfg!(target_os = "linux") {
        fs::read_dir(format!("/proc/{pid}/fd")).is_ok_and(|dir| {
            dir.flatten()
                .any(|fd| fs::read_link(fd.path()).is_ok_and(|path| path == journal))
        })
    } else {
        let journal = fs::canonicalize(journal).unwrap_or_else(|_| journal.to_path_buf());
        Command::new("/usr/sbin/lsof")
            .args(["-p", &pid.to_string(), "-Fn"])
            .output()
            .is_ok_and(|out| {
                String::from_utf8_lossy(&out.stdout).lines().any(|line| {
                    line.strip_prefix('n').is_some_and(|path| {
                        let path = Path::new(path);
                        path == journal || fs::canonicalize(path).is_ok_and(|path| path == journal)
                    })
                })
            })
    }
}
