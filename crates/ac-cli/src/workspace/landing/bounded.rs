//! Bounded child execution with process-group kill on timeout.
use super::Result;
use std::{
    fs::File,
    io::{Read, Seek, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

pub(crate) fn bounded(command: Command, input: &[u8]) -> Result<Vec<u8>> {
    bounded_for(command, input, std::time::Duration::from_secs(2))
}
pub(crate) fn bounded_for(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
) -> Result<Vec<u8>> {
    bounded_mode(command, input, duration, true, None, None)
}
pub(crate) fn bounded_nested(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
) -> Result<Vec<u8>> {
    bounded_mode(command, input, duration, false, None, None)
}

pub(crate) fn bounded_diagnostic_for(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
) -> Result<Vec<u8>> {
    let stderr = tempfile::tempfile()?;
    let stdout = tempfile::tempfile()?;
    match bounded_mode(command, input, duration, true, Some(&stderr), Some(&stdout)) {
        Ok(output) => Ok(output),
        Err(error) => {
            let stderr = diagnostic(&stderr).unwrap_or_default();
            let stdout = diagnostic(&stdout).unwrap_or_default();
            let mut notes = Vec::new();
            if !stdout.is_empty() {
                notes.push(format!("stdout: {stdout}"));
            }
            if !stderr.is_empty() {
                notes.push(format!("stderr: {stderr}"));
            }
            if notes.is_empty() {
                Err(error)
            } else {
                Err(format!("{error}; {}", notes.join("; ")).into())
            }
        }
    }
}

fn diagnostic(file: &File) -> std::io::Result<String> {
    let mut file = file.try_clone()?;
    let length = file.metadata()?.len();
    file.seek(std::io::SeekFrom::Start(length.saturating_sub(4096)))?;
    let mut bytes = Vec::new();
    file.take(4096).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" "))
}

fn remember(file: Option<&File>, bytes: &[u8]) {
    let Some(file) = file else { return };
    let start = bytes.len().saturating_sub(4096);
    let Ok(mut file) = file.try_clone() else {
        return;
    };
    let _ = file.set_len(0);
    let _ = file.seek(std::io::SeekFrom::Start(0));
    let _ = file.write_all(&bytes[start..]);
}

pub(crate) fn bounded_mode(
    mut command: Command,
    input: &[u8],
    duration: std::time::Duration,
    group: bool,
    stderr: Option<&File>,
    stdout_note: Option<&File>,
) -> Result<Vec<u8>> {
    if group {
        command.process_group(0);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(match stderr {
            Some(file) => Stdio::from(file.try_clone()?),
            None => Stdio::null(),
        });
    let mut child = match command.spawn() {
        Err(error) if error.raw_os_error() == Some(26) => {
            std::thread::sleep(std::time::Duration::from_millis(25));
            command.spawn()?
        }
        result => result?,
    };
    let pid = rustix::process::Pid::from_raw(child.id() as i32).ok_or("invalid provider pid")?;
    #[cfg(target_os = "linux")]
    let exit = rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()).ok();
    let kill = || {
        if group {
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        } else {
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
        }
    };
    if let Err(error) = child
        .stdin
        .take()
        .ok_or("provider stdin unavailable")?
        .write_all(input)
        && error.kind() != std::io::ErrorKind::BrokenPipe
    {
        kill();
        let _ = child.wait();
        return Err(error.into());
    }
    let mut stdout = child.stdout.take().ok_or("provider stdout unavailable")?;
    let flags = rustix::fs::fcntl_getfl(&stdout)?;
    rustix::fs::fcntl_setfl(&stdout, flags | rustix::fs::OFlags::NONBLOCK)?;
    let mut bytes = Vec::new();
    let until = std::time::Instant::now() + duration;
    loop {
        let mut buf = [0u8; 4096];
        let read = stdout.read(&mut buf);
        match read {
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => (),
            Err(error) => {
                remember(stdout_note, &bytes);
                kill();
                let _ = child.wait();
                return Err(error.into());
            }
        }
        if bytes.len() > 65536 {
            remember(stdout_note, &bytes);
            kill();
            let _ = child.wait();
            return Err("landing provider output exceeds limit".into());
        }
        if let Some(status) = child.try_wait()? {
            kill();
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        bytes.extend_from_slice(&buf[..n]);
                        if bytes.len() > 65536 {
                            remember(stdout_note, &bytes);
                            return Err("landing provider output exceeds limit".into());
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(error) => {
                        remember(stdout_note, &bytes);
                        return Err(error.into());
                    }
                }
            }
            if !status.success() {
                remember(stdout_note, &bytes);
                return Err(format!(
                    "landing provider failed with {status}; re-observe before retry"
                )
                .into());
            }
            return Ok(bytes);
        }
        if std::time::Instant::now() >= until {
            remember(stdout_note, &bytes);
            kill();
            let _ = child.wait();
            return Err("landing provider timed out; outcome unknown, re-observe".into());
        }
        // A descendant can inherit stdout, or the child can close it before exiting.
        // Watch exit independently and stop polling the pipe at EOF (persistent HUP).
        #[cfg(target_os = "linux")]
        if let Some(exit) = &exit {
            use rustix::event::{PollFd, PollFlags, poll};
            let mut fds = [
                PollFd::new(exit, PollFlags::IN),
                PollFd::new(&stdout, PollFlags::IN),
            ];
            let count = if matches!(read, Ok(0)) { 1 } else { 2 };
            if let Ok(timeout) = until
                .saturating_duration_since(std::time::Instant::now())
                .try_into()
                && matches!(
                    poll(&mut fds[..count], Some(&timeout)),
                    Ok(_) | Err(rustix::io::Errno::INTR)
                )
            {
                continue;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
