use super::Result;
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{self, Write},
    os::fd::AsFd,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const READ_CAP: usize = 32 * 1024 * 1024;
const READ_CHUNK: usize = 8 * 1024;
const DRAIN_GRACE: Duration = Duration::from_secs(2);
const KILL_GRACE: Duration = Duration::from_secs(5);
const POLL_SLEEP: Duration = Duration::from_millis(5);

pub(super) struct Launch {
    pub(super) child: Child,
    pub(super) pid: u32,
    pub(super) start: Option<String>,
}

pub(super) struct Exec {
    pub(super) session: Option<String>,
    pub(super) tokens: Value,
    pub(super) result: Option<String>,
    pub(super) exit: Option<i32>,
    pub(super) timed_out: bool,
    pub(super) error: Option<String>,
}

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) seconds: u64,
    pub(super) read_cap: usize,
    pub(super) drain_grace: Duration,
    pub(super) kill_grace: Duration,
    pub(super) read_size: usize,
}

impl Limits {
    fn new(seconds: u64) -> Self {
        Self {
            seconds,
            read_cap: READ_CAP,
            drain_grace: DRAIN_GRACE,
            kill_grace: KILL_GRACE,
            read_size: READ_CHUNK,
        }
    }
}

pub(super) fn process_start(pid: u32) -> Option<String> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = text.rsplit_once(')')?.1.trim_start();
    rest.split_whitespace().nth(19).map(str::to_owned)
}

pub(super) fn pid_alive(pid: u32, start: Option<&str>) -> bool {
    let Some(now) = process_start(pid) else {
        return false;
    };
    start.is_none_or(|expected| expected == now)
}

fn read_pid(path: &Path, child: &mut Child) -> Result<(u32, Option<String>)> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok(text) = fs::read_to_string(path)
            && let Ok(pid) = text.trim().parse::<u32>()
        {
            return Ok((pid, process_start(pid)));
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                return Err("The turn launcher exited before recording its pid".into());
            }
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.into());
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("Timed out waiting for the turn launcher pid".into())
}

pub(super) fn wrapper(args: &[String]) -> Result<()> {
    if args.len() < 2 {
        return Err("usage: ac worker _turn-exec PIDFILE PROGRAM [ARG...]".into());
    }
    let pid_file = Path::new(&args[0]);
    let staged = pid_file.with_extension("new");
    let mut file = File::create(&staged)?;
    write!(&mut file, "{}", std::process::id())?;
    file.sync_all()?;
    fs::rename(&staged, pid_file)?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    if line.trim() != "go" {
        return Err("Turn launcher was not released".into());
    }
    use std::os::unix::process::CommandExt;
    let mut command = Command::new(&args[1]);
    command.args(&args[2..]);
    let error = command.exec();
    Err(format!("Could not exec turn CLI: {error}").into())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn(
    binding: &ac_agents::account::Binding,
    agent: &str,
    profile: Option<&str>,
    model: Option<&str>,
    tree: &Path,
    instruction: &str,
    resume: Option<&str>,
    provider_key: Option<&(String, String)>,
    pid_file: &Path,
) -> Result<Launch> {
    if !ac_agents::worker::worker(agent).is_some_and(|worker| worker.turn_recipe()) {
        return Err(format!("Turn mode has no recipe for {agent} in this first piece").into());
    }
    let mut args = vec!["exec".to_owned()];
    if let Some(profile) = profile {
        args.extend(["--profile".into(), profile.to_owned()]);
    }
    if resume.is_some() {
        args.push("resume".to_owned());
    }
    args.extend([
        "--json".into(),
        "--skip-git-repo-check".into(),
        "--dangerously-bypass-approvals-and-sandbox".into(),
    ]);
    if let Some(model) = model {
        args.extend(["--model".into(), model.to_owned()]);
    }
    if let Some(session) = resume {
        args.push(session.to_owned());
    }
    args.push(instruction.to_owned());
    let mut command = Command::new(std::env::current_exe()?);
    command
        .env_clear()
        .current_dir(tree)
        .args(["worker", "_turn-exec"])
        .arg(pid_file)
        .arg(agent)
        .args(&args);
    binding.apply(&mut command);
    if let Some((variable, value)) = provider_key {
        command.env(variable, value);
    }
    if let Ok(lang) = std::env::var("LANG") {
        command.env("LANG", lang);
    }
    launch(command, pid_file)
}

fn launch(mut command: Command, pid_file: &Path) -> Result<Launch> {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let (pid, start) = read_pid(pid_file, &mut child)?;
    Ok(Launch { child, pid, start })
}

pub(super) fn release(launch: &mut Launch) -> Result<()> {
    let mut input = launch
        .child
        .stdin
        .take()
        .ok_or("Missing turn launcher stdin")?;
    input.write_all(b"go\n")?;
    input.flush()?;
    drop(input);
    Ok(())
}

pub(super) fn kill_group_pid(pid: u32) {
    if let Some(pid) = rustix::process::Pid::from_raw(pid as i32) {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
    }
}

fn leader_exited(pid: u32) -> bool {
    let Some(pid) = rustix::process::Pid::from_raw(pid as i32) else {
        return true;
    };
    matches!(
        rustix::process::waitid(
            rustix::process::WaitId::Pid(pid),
            rustix::process::WaitIdOptions::EXITED
                | rustix::process::WaitIdOptions::NOHANG
                | rustix::process::WaitIdOptions::NOWAIT,
        ),
        Ok(Some(_)) | Err(rustix::io::Errno::CHILD)
    )
}

fn nonblocking<F: AsFd>(fd: &F) -> io::Result<()> {
    let flags = rustix::fs::fcntl_getfl(fd).map_err(io::Error::from)?;
    rustix::fs::fcntl_setfl(fd, flags | rustix::fs::OFlags::NONBLOCK).map_err(io::Error::from)
}

fn kill_and_reap(child: &mut Child, pid: u32, grace: Duration) {
    kill_group_pid(pid);
    let deadline = Instant::now() + grace;
    loop {
        if matches!(child.try_wait(), Ok(Some(_))) || Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(POLL_SLEEP);
    }
}

pub(super) fn terminate(launch: &mut Launch) {
    kill_and_reap(&mut launch.child, launch.pid, KILL_GRACE);
}

mod collect_impl;
pub(super) use collect_impl::collect;
#[cfg(test)]
pub(super) use collect_impl::collect_with;

#[cfg(test)]
#[path = "turn_exec_test.rs"]
mod tests;
