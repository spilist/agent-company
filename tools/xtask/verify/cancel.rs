//! Parent/child cancellation cases for the verification lane lease.
use super::*;
use rustix::process::{Pid, Signal, kill_process, kill_process_group};
use std::{
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    process::{Child, ExitStatus},
    time::Duration,
};

struct Running {
    parent: Child,
    group: Pid,
    survivor: Option<Pid>,
}

impl Running {
    fn stop_parent(&mut self, signal: Signal) -> Result<ExitStatus> {
        kill_process(self.group, signal)?;
        Ok(self.parent.wait()?)
    }

    fn kill_survivor(&mut self) -> Result {
        let Some(pid) = self.survivor.take() else {
            return Ok(());
        };
        Ok(kill_process(pid, Signal::KILL)?)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.kill_survivor();
        let _ = kill_process_group(self.group, Signal::KILL);
        let _ = self.parent.wait();
    }
}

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
    for (signal, mode) in [
        (Signal::TERM, "hold"),
        (Signal::KILL, "hold"),
        (Signal::TERM, "link"),
        (Signal::KILL, "link"),
    ] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().to_str().ok_or("Non-UTF-8 path")?;
        let parent = Command::new(std::env::current_exe()?)
            .args(["verify-lock-probe", path, "cancel.lock", "cancel", mode])
            .stdout(Stdio::piped())
            .process_group(0)
            .spawn()?;
        let group = Pid::from_raw(parent.id() as i32).ok_or("Invalid cancel parent PID")?;
        let mut running = Running {
            parent,
            group,
            survivor: None,
        };
        let mut line = String::new();
        let out = running
            .parent
            .stdout
            .take()
            .ok_or("No cancel probe output")?;
        BufReader::new(out).read_line(&mut line)?;
        let mut fields = line.split_whitespace();
        let survivor: i32 = fields
            .next()
            .ok_or("Missing cancel survivor PID")?
            .parse()?;
        let lock = fields.next().ok_or("Missing cancel lock name")?.to_owned();
        running.survivor = Some(Pid::from_raw(survivor).ok_or("Invalid cancel survivor PID")?);
        let exited = running.stop_parent(signal)?;
        let busy = probe(path, &lock)?;
        let killed = running.kill_survivor();
        if exited.success() || killed.is_err() {
            return Err(format!(
                "Cancel probe ended unexpectedly: {exited:?}, survivor kill {killed:?}"
            )
            .into());
        }
        assert_eq!(busy, "busy", "signal {signal:?}, mode {mode}");
        wait_for_free(path, &lock)?;
    }
    Ok(())
}

pub(super) fn cancel_probe(dir: &str, mode: &str) -> Result {
    let lease = super::lanes::acquire_in(Path::new(dir))?;
    let mut child = Command::new(std::env::current_exe()?)
        .args(["verify-lock-probe", dir, "cancel", mode])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut line = String::new();
    let out = child.stdout.take().ok_or("No child probe output")?;
    BufReader::new(out).read_line(&mut line)?;
    if mode == "link" {
        child.wait()?;
    }
    println!("{} {}", line.trim(), lease.lock_name());
    std::thread::sleep(Duration::from_secs(60));
    Ok(())
}

pub(super) fn link_probe(dir: &str) -> Result {
    let child = Command::new(std::env::current_exe()?)
        .args(["verify-lock-probe", dir, "cancel", "hold"])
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
