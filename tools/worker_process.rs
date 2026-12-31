use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub type Result<T> = std::result::Result<T, String>;

pub fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "could not start".to_string())?;
    out.status
        .success()
        .then_some(out.stdout)
        .ok_or_else(|| "command failed".to_string())
}

pub fn version(path: &Path) -> Result<String> {
    let bytes = output(Command::new(path).arg("--version"))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "invalid version".to_string())?;
    let value = text
        .split_whitespace()
        .last()
        .ok_or_else(|| "missing version".to_string())?;
    if value.len() > 64
        || !value.starts_with(|c: char| c.is_ascii_digit())
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
    {
        return Err("unexpected version output".to_string());
    }
    Ok(value.to_owned())
}

pub fn executable(name: &str) -> Result<PathBuf> {
    env::split_paths(&env::var_os("PATH").ok_or_else(|| "missing PATH".to_string())?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| "worker CLI missing".to_string())
}

pub fn pids(name: &str) -> Result<Vec<u32>> {
    let out = Command::new("pgrep")
        .args(["-x", name])
        .output()
        .map_err(|_| "cannot check running processes".to_string())?;
    match out.status.code() {
        Some(0) => out
            .stdout
            .split(|byte: &u8| byte.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .map(|part| {
                std::str::from_utf8(part)
                    .ok()
                    .and_then(|text| text.parse::<u32>().ok())
                    .ok_or_else(|| "cannot check running processes".to_string())
            })
            .collect(),
        Some(1) => Ok(Vec::new()),
        _ => Err("cannot check running processes".to_string()),
    }
}

pub fn env_has_worker_pi(bytes: &[u8]) -> bool {
    bytes
        .split(|byte: &u8| *byte == 0 || byte.is_ascii_whitespace())
        .any(|entry| {
            entry
                .strip_prefix(b"AC_WORKER_PI=")
                .is_some_and(|value| value == b"1" || value.eq_ignore_ascii_case(b"true"))
        })
}

fn environ(pid: u32) -> Result<Vec<u8>> {
    #[cfg(target_os = "linux")]
    {
        fs::read(format!("/proc/{pid}/environ"))
            .map_err(|_| "cannot read running process environment".to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        output(Command::new("ps").args(["eww", "-p", &pid.to_string(), "-o", "command="]))
            .map_err(|_| "cannot read running process environment".to_string())
    }
}

pub fn pi_state() -> Result<(bool, bool)> {
    let mut worker = false;
    let mut personal = false;
    for pid in pids("pi")? {
        let is_worker = environ(pid).is_ok_and(|bytes| env_has_worker_pi(&bytes));
        if is_worker {
            worker = true;
        } else {
            personal = true;
        }
    }
    Ok((worker, personal))
}

pub fn running(name: &str) -> Result<bool> {
    Ok(!pids(name)?.is_empty())
}

#[cfg(test)]
mod tests {
    use super::env_has_worker_pi;

    #[test]
    fn only_marked_worker_pi_is_separate_from_personal_pi() {
        assert!(env_has_worker_pi(b"HOME=/tmp\0AC_WORKER_PI=1\0PATH=/bin\0"));
        assert!(env_has_worker_pi(b"AC_WORKER_PI=TRUE\0"));
        assert!(!env_has_worker_pi(b"HOME=/tmp\0PATH=/bin\0"));
        assert!(!env_has_worker_pi(b"AC_WORKER_PI=0\0"));
        assert!(!env_has_worker_pi(b"PREFIX_AC_WORKER_PI=1\0"));
    }
}
