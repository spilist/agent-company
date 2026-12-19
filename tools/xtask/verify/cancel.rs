//! Parent/child cancellation cases for the verification lane lease.
use super::*;
use std::{
    io::{BufRead, BufReader},
    time::Duration,
};

fn probe(dir: &str, name: &str) -> Result<String> {
    let out = Command::new(std::env::current_exe()?)
        .args(["verify-lock-probe", dir, name])
        .output()?;
    if !out.status.success() {
        return Err(format!("Lock probe failed: {:?}", out.status).into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

fn wait_for_free(dir: &str, name: &str) -> Result {
    for _ in 0..40 {
        if probe(dir, name)? == "acquired" {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("Lane lock stayed busy after the surviving descendant ended".into())
}

pub(super) fn cases() -> Result {
    use rustix::process::{Pid, Signal, kill_process};
    for (signal, mode) in [
        (Signal::TERM, "hold"),
        (Signal::KILL, "hold"),
        (Signal::TERM, "link"),
        (Signal::KILL, "link"),
    ] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().to_str().ok_or("Non-UTF-8 path")?;
        let mut parent = Command::new(std::env::current_exe()?)
            .args(["verify-lock-probe", path, "cancel.lock", "cancel", mode])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut line = String::new();
        let out = parent.stdout.take().ok_or("No cancel probe output")?;
        BufReader::new(out).read_line(&mut line)?;
        let survivor: i32 = line.trim().parse()?;
        let parent_pid = Pid::from_raw(parent.id() as i32).ok_or("Invalid cancel parent PID")?;
        kill_process(parent_pid, signal)?;
        let exited = parent.wait()?;
        let busy = probe(path, "cancel.lock")?;
        let child_pid = Pid::from_raw(survivor).ok_or("Invalid cancel survivor PID")?;
        let killed = kill_process(child_pid, Signal::KILL);
        if exited.success() || killed.is_err() {
            return Err(format!(
                "Cancel probe ended unexpectedly: {exited:?}, survivor kill {killed:?}"
            )
            .into());
        }
        assert_eq!(busy, "busy", "signal {signal:?}, mode {mode}");
        wait_for_free(path, "cancel.lock")?;
    }
    Ok(())
}

pub(super) fn cancel_probe(dir: &str, name: &str, mode: &str) -> Result {
    let _lease =
        super::lanes::acquire_file(Path::new(dir), name)?.ok_or("Cancel probe lock busy")?;
    let mut child = Command::new(std::env::current_exe()?)
        .args(["verify-lock-probe", dir, name, mode])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut line = String::new();
    let out = child.stdout.take().ok_or("No child probe output")?;
    BufReader::new(out).read_line(&mut line)?;
    if mode == "link" {
        child.wait()?;
    }
    println!("{}", line.trim());
    std::thread::sleep(Duration::from_secs(60));
    Ok(())
}

pub(super) fn link_probe(dir: &str, name: &str) -> Result {
    let child = Command::new(std::env::current_exe()?)
        .args(["verify-lock-probe", dir, name, "hold"])
        .stdout(Stdio::null())
        .spawn()?;
    println!("{}", child.id());
    Ok(())
}

pub(super) fn hold_probe() -> Result {
    println!("{}", std::process::id());
    std::thread::sleep(Duration::from_secs(60));
    Ok(())
}
