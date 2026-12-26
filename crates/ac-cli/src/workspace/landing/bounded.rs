//! Bounded child execution with process-group kill on timeout.
use super::Result;
use std::{
    io::{Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

const DIAGNOSTIC_TAIL: usize = 4096;

#[derive(Clone, Default)]
pub(crate) struct BoundedTail(Arc<Mutex<Vec<u8>>>);

impl BoundedTail {
    pub(in crate::workspace) fn drain<R: Read + Send + 'static>(
        &self,
        mut reader: R,
    ) -> std::thread::JoinHandle<()> {
        let tail = self.clone();
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            loop {
                match reader.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => tail.remember(&bytes[..count]),
                }
            }
        })
    }

    pub(in crate::workspace) fn text(&self) -> String {
        let bytes = self.0.lock().unwrap_or_else(|error| error.into_inner());
        sanitize(&bytes)
    }

    fn remember(&self, bytes: &[u8]) {
        let mut tail = self.0.lock().unwrap_or_else(|error| error.into_inner());
        let keep = bytes.len().min(DIAGNOSTIC_TAIL);
        let incoming = &bytes[bytes.len() - keep..];
        if incoming.len() >= DIAGNOSTIC_TAIL {
            tail.clear();
            tail.extend_from_slice(incoming);
            return;
        }
        let drop = tail
            .len()
            .saturating_add(incoming.len())
            .saturating_sub(DIAGNOSTIC_TAIL);
        if drop > 0 {
            let drop = drop.min(tail.len());
            tail.drain(..drop);
        }
        tail.extend_from_slice(incoming);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .len()
    }
}

struct BoundedJoin(Option<std::thread::JoinHandle<()>>);

impl Drop for BoundedJoin {
    fn drop(&mut self) {
        let Some(handle) = self.0.take() else {
            return;
        };
        let until = std::time::Instant::now() + std::time::Duration::from_millis(250);
        while !handle.is_finished() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if handle.is_finished() {
            let _ = handle.join();
        }
    }
}

fn sanitize(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn bounded(command: Command, input: &[u8]) -> Result<Vec<u8>> {
    bounded_for(command, input, std::time::Duration::from_secs(2))
}
pub(crate) fn bounded_for(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
) -> Result<Vec<u8>> {
    bounded_mode(command, input, duration, true, OUTPUT_LIMIT, None, None)
}
pub(crate) fn bounded_nested(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
) -> Result<Vec<u8>> {
    bounded_nested_limit(command, input, duration, OUTPUT_LIMIT)
}
pub(crate) fn bounded_nested_limit(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
    limit: usize,
) -> Result<Vec<u8>> {
    bounded_mode(command, input, duration, false, limit, None, None)
}
pub(crate) const OUTPUT_LIMIT: usize = 65536;

pub(crate) fn bounded_diagnostic_for(
    step: &'static str,
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
    secret: Option<&str>,
) -> Result<Vec<u8>> {
    let stderr = BoundedTail::default();
    let stdout = BoundedTail::default();
    bounded_mode(
        command,
        input,
        duration,
        true,
        OUTPUT_LIMIT,
        Some(&stderr),
        Some(&stdout),
    )
    .map_err(|error| {
        let notes = [("stdout", stdout.text()), ("stderr", stderr.text())];
        keep_on_host(step, error, &notes, secret)
    })
}

fn keep_on_host(
    step: &'static str,
    error: Box<dyn std::error::Error>,
    notes: &[(&str, String)],
    secret: Option<&str>,
) -> Box<dyn std::error::Error> {
    let mut raw = notes
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(name, text)| format!("{name}: {text}\n"))
        .collect::<String>();
    if let Some(secret) = secret.filter(|secret| !secret.is_empty()) {
        raw = raw.replace(secret, "[redacted]");
    }
    let kept = crate::host_output::HostFailure::keep(
        &crate::host_output::directory(),
        step,
        None,
        &format!("{error}\n"),
        raw.as_bytes(),
    );
    format!("{kept}; {error}").into()
}

pub(in crate::workspace) fn key_text(ac: &Path, copy: &Path) -> Result<String> {
    key_text_for(ac, copy, std::time::Duration::from_secs(30))
}

fn key_text_for(ac: &Path, copy: &Path, duration: std::time::Duration) -> Result<String> {
    let mut command = Command::new(ac);
    command.args(["workspace", "key"]).arg(copy);
    key_output(command, duration)
}

fn key_output(command: Command, duration: std::time::Duration) -> Result<String> {
    let stderr = BoundedTail::default();
    bounded_mode(
        command,
        &[],
        duration,
        true,
        OUTPUT_LIMIT,
        Some(&stderr),
        None,
    )
    .map(|output| String::from_utf8_lossy(&output).trim().to_string())
    .map_err(|error| {
        keep_on_host(
            "screen server key",
            error,
            &[("stderr", stderr.text())],
            None,
        )
    })
}

pub(in crate::workspace) fn stop_child(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
        return;
    }
    drop(child.stdin.take());
    let graceful = std::time::Instant::now() + std::time::Duration::from_millis(500);
    while std::time::Instant::now() < graceful {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    terminate_child(child);
}

pub(in crate::workspace) fn stop_owned_group(file: &Path) {
    let Some(pid) = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| text.trim().parse::<i32>().ok())
        .and_then(rustix::process::Pid::from_raw)
    else {
        return;
    };
    let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
}

#[cfg(not(target_os = "linux"))]
pub(in crate::workspace) fn stop_child_now(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
        return;
    }
    drop(child.stdin.take());
    terminate_child(child);
}

fn terminate_child(child: &mut Child) {
    if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < until {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::{BoundedTail, key_text_for, stop_child};
    use std::{
        fs,
        os::unix::process::CommandExt,
        path::Path,
        process::{Command, Stdio},
        time::Duration,
    };

    #[test]
    fn unbounded_key_output_is_stopped_without_echoing_it() {
        let error = key_text_for(Path::new("yes"), Path::new("/tmp"), Duration::from_secs(1))
            .unwrap_err()
            .to_string();
        assert!(error.contains("output exceeds limit"), "{error}");
        assert!(!error.contains("workspace"), "{error}");
    }

    #[test]
    fn key_failure_keeps_stderr_without_echoing_stdout() {
        let command = Command::new(crate::process_support::fixture_binary());
        let mut command = command;
        command.arg("key-fail");
        let error = super::key_output(command, Duration::from_secs(2))
            .unwrap_err()
            .to_string();
        assert!(!error.contains("key store unreadable"), "{error}");
        assert!(!error.contains("secret-key"), "{error}");
        let kept = crate::audit_tests::kept_text(&error);
        assert!(kept.contains("key store unreadable"), "{kept}");
        assert!(!kept.contains("secret-key"), "{kept}");
    }

    #[test]
    fn hanging_capture_child_is_killed_and_reaped() {
        let mut child = Command::new("sleep")
            .arg("10")
            .process_group(0)
            .spawn()
            .unwrap();
        stop_child(&mut child);
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn a_recorded_browser_group_is_killed_after_its_driver_exits() {
        let dir = tempfile::tempdir().unwrap();
        let owner = dir.path().join("owner");
        let mut browser = Command::new(crate::process_support::fixture_binary())
            .arg("sleep-server")
            .process_group(0)
            .spawn()
            .unwrap();
        fs::write(&owner, browser.id().to_string()).unwrap();
        super::stop_owned_group(&owner);
        assert!(!browser.wait().unwrap().success());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn cleanup_closes_wrapper_input_before_killing_the_wrapper_group() {
        let dir = tempfile::tempdir().unwrap();
        let pid = dir.path().join("server.pid");
        let mut wrapper = Command::new(crate::process_support::fixture_binary())
            .arg("wrapper")
            .env("FIXTURE_SERVER_PID", &pid)
            .stdin(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while !pid.is_file() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let server = fs::read_to_string(&pid)
            .unwrap()
            .trim()
            .parse::<u32>()
            .unwrap();
        stop_child(&mut wrapper);
        assert!(wrapper.try_wait().unwrap().is_some());
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while Path::new(&format!("/proc/{server}")).exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!Path::new(&format!("/proc/{server}")).exists());
    }

    #[test]
    fn sustained_stderr_keeps_only_a_useful_bounded_tail() {
        let tail = BoundedTail::default();
        let mut producer = Command::new(crate::process_support::fixture_binary())
            .arg("diagnostic-sustained")
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        tail.drain(producer.stderr.take().unwrap());
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !tail.text().contains("last dependency failure") && std::time::Instant::now() < until
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(tail.len() <= super::DIAGNOSTIC_TAIL);
        assert!(tail.text().contains("last dependency failure"));
        stop_child(&mut producer);
    }
}

fn remember(file: Option<&BoundedTail>, bytes: &[u8]) {
    let Some(file) = file else { return };
    let start = bytes.len().saturating_sub(4096);
    file.remember(&bytes[start..]);
}

pub(crate) fn bounded_mode(
    mut command: Command,
    input: &[u8],
    duration: std::time::Duration,
    group: bool,
    limit: usize,
    stderr: Option<&BoundedTail>,
    stdout_note: Option<&BoundedTail>,
) -> Result<Vec<u8>> {
    if group {
        command.process_group(0);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(match stderr {
            Some(_) => Stdio::piped(),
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
    let _stderr_drain = match (stderr, child.stderr.take()) {
        (Some(tail), Some(stderr)) => Some(BoundedJoin(Some(tail.drain(stderr)))),
        _ => None,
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
        if bytes.len() > limit {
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
                        if bytes.len() > limit {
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
