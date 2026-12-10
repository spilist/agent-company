//! Bounded child execution with process-group kill on timeout.
use super::Result;
use std::{
    io::{Read, Write},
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
    bounded_mode(command, input, duration, true)
}
pub(crate) fn bounded_nested(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
) -> Result<Vec<u8>> {
    bounded_mode(command, input, duration, false)
}
pub(crate) fn bounded_mode(
    mut command: Command,
    input: &[u8],
    duration: std::time::Duration,
    group: bool,
) -> Result<Vec<u8>> {
    if group {
        command.process_group(0);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Err(error) if error.raw_os_error() == Some(26) => {
            std::thread::sleep(std::time::Duration::from_millis(25));
            command.spawn()?
        }
        result => result?,
    };
    let pid = rustix::process::Pid::from_raw(child.id() as i32).ok_or("invalid provider pid")?;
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
        match stdout.read(&mut buf) {
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => (),
            Err(error) => {
                kill();
                let _ = child.wait();
                return Err(error.into());
            }
        }
        if bytes.len() > 65536 {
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
                            return Err("landing provider output exceeds limit".into());
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(error) => return Err(error.into()),
                }
            }
            if !status.success() {
                return Err("landing provider failed; re-observe before retry".into());
            }
            return Ok(bytes);
        }
        if std::time::Instant::now() >= until {
            kill();
            let _ = child.wait();
            return Err("landing provider timed out; outcome unknown, re-observe".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
