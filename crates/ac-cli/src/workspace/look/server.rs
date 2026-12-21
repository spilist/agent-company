use super::{CaptureFailure, Result};
#[cfg(not(target_os = "linux"))]
use std::process::Stdio;
use std::{
    io::Read,
    os::unix::process::CommandExt,
    process::Command,
    time::{Duration, Instant},
};

const LAUNCH_FAILED: &str = "Cannot launch disposable server";

fn scan_listening<R: Read>(mut reader: R, ready: impl FnOnce(bool)) -> bool {
    const MAX_LINE: usize = 4096;
    const READY: &[u8] = b"Workspace listening on ";
    let mut line = Vec::with_capacity(128);
    let mut overlong = false;
    let mut buffer = [0; 4096];
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) | Err(_) => return false,
            Ok(count) => count,
        };
        for byte in &buffer[..count] {
            if *byte == b'\n' {
                if !overlong && line == LAUNCH_FAILED.as_bytes() {
                    ready(false);
                    return false;
                }
                if !overlong && line.starts_with(READY) {
                    ready(true);
                    let _ = std::io::copy(&mut reader, &mut std::io::sink());
                    return true;
                }
                line.clear();
                overlong = false;
            } else if !overlong && line.len() < MAX_LINE {
                line.push(*byte);
            } else {
                line.clear();
                overlong = true;
            }
        }
    }
}

pub(super) fn wait_listening(
    child: &mut std::process::Child,
) -> std::result::Result<(), CaptureFailure> {
    let stdout = child.stdout.take().expect("stdout is piped above");
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        scan_listening(stdout, |ready| {
            let _ = send.send(ready);
        });
    });
    let reason = match recv.recv_timeout(Duration::from_secs(15)) {
        Ok(true) => return Ok(()),
        Ok(false) => return Err(CaptureFailure::ServerUnavailable(LAUNCH_FAILED.into())),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            "The disposable server closed its output before readiness"
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            "The disposable server did not start listening within 15 seconds"
        }
    };
    Err(match exited(child) {
        Some(status) => CaptureFailure::ServerExit(format!("{reason}: {status}")),
        None => CaptureFailure::ServerUnavailable(reason.into()),
    })
}

// A crashing server can drop its pipes and connections just before it can be reaped.
pub(super) fn exited(child: &mut std::process::Child) -> Option<std::process::ExitStatus> {
    let until = Instant::now() + Duration::from_millis(500);
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            status => return status.ok().flatten(),
        }
    }
}

pub(in crate::workspace) fn serve(parent: &str, ac: &str, args: [&str; 4]) -> Result<()> {
    launch(parent, ac, args).inspect_err(|_| println!("{LAUNCH_FAILED}"))
}

#[cfg(target_os = "linux")]
fn launch(parent: &str, ac: &str, args: [&str; 4]) -> Result<()> {
    use rustix::process::{
        Pid, Signal, getppid, parent_process_death_signal, set_parent_process_death_signal,
    };

    let expected = parent.parse::<i32>()?;
    set_parent_process_death_signal(Some(Signal::KILL))?;
    if parent_process_death_signal()? != Some(Signal::KILL)
        || getppid().map(Pid::as_raw_pid) != Some(expected)
    {
        return Err("Cannot confirm the capture owner".into());
    }
    Err(Command::new(ac)
        .args(["workspace", "serve"])
        .args(args)
        .exec()
        .into())
}

#[cfg(not(target_os = "linux"))]
fn launch(_parent: &str, ac: &str, args: [&str; 4]) -> Result<()> {
    let mut server = Command::new(ac)
        .args(["workspace", "serve"])
        .args(args)
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()?;
    let (send, recv) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        drop(send);
    });
    loop {
        if let Some(status) = server.try_wait()? {
            std::process::exit(status.code().unwrap_or(1));
        }
        if recv.recv_timeout(Duration::from_millis(20))
            != Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            crate::workspace::landing::stop_child_now(&mut server);
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests;
