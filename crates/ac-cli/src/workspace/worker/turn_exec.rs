//! Bounded one-shot CLI execution for a paneless turn, with a PID handshake before exec.
use super::Result;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, channel},
    thread::JoinHandle,
    time::{Duration, Instant},
};

const READ_CAP: usize = 32 * 1024 * 1024;

pub(super) struct Launch {
    pub(super) child: Child,
    pub(super) pid: u32,
    pub(super) start: Option<String>,
    stdout: Receiver<String>,
    stderr: Receiver<String>,
    readers: Vec<JoinHandle<()>>,
}

pub(super) struct Exec {
    pub(super) session: Option<String>,
    pub(super) tokens: Value,
    pub(super) result: Option<String>,
    pub(super) exit: Option<i32>,
    pub(super) timed_out: bool,
    pub(super) error: Option<String>,
}

fn lines<R: Read + Send + 'static>(pipe: R, tx: mpsc::Sender<String>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        for line in BufReader::new(pipe)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if tx.send(line).is_err() {
                break;
            }
        }
    })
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
        if child.try_wait()?.is_some() {
            return Err("The turn launcher exited before recording its pid".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    Err("Timed out waiting for the turn launcher pid".into())
}

/// Hidden `ac worker _turn-exec` launcher: record this PID, wait for one `go`
/// line on stdin, then replace this process with the CLI. A parent that dies
/// closes stdin, so the CLI never starts.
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
    let (out_tx, stdout) = channel();
    let (err_tx, stderr) = channel();
    let mut readers = Vec::new();
    if let Some(pipe) = child.stdout.take() {
        readers.push(lines(pipe, out_tx));
    }
    if let Some(pipe) = child.stderr.take() {
        readers.push(lines(pipe, err_tx));
    }
    Ok(Launch {
        child,
        pid,
        start,
        stdout,
        stderr,
        readers,
    })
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

fn kill_group(child: &mut Child) {
    kill_group_pid(child.id());
    let _ = child.kill();
}

fn append(log: &Path, line: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log) {
        let _ = writeln!(file, "{line}");
    }
}

fn num(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_u64))
}

fn event_error(value: &Value) -> Option<String> {
    let kind = value["type"].as_str().unwrap_or_default();
    if !matches!(kind, "error" | "turn.failed" | "failed") {
        return None;
    }
    Some(
        value["error"]["message"]
            .as_str()
            .or_else(|| value["error"].as_str())
            .or_else(|| value["message"].as_str())
            .unwrap_or("CLI error event")
            .to_owned(),
    )
}

struct Events {
    session: Option<String>,
    tokens: Value,
    result: Option<String>,
}

impl Events {
    fn new() -> Self {
        Self {
            session: None,
            tokens: json!({}),
            result: None,
        }
    }

    fn feed(
        &mut self,
        line: &str,
        on_session: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<Option<String>> {
        let value: Value =
            serde_json::from_str(line).map_err(|e| format!("CLI output is not JSON: {e}"))?;
        if let Some(message) = event_error(&value) {
            return Ok(Some(message));
        }
        if let Some(session) = value["thread_id"]
            .as_str()
            .or_else(|| value["thread"]["id"].as_str())
            .or_else(|| value["sessionID"].as_str())
            .filter(|s| !s.trim().is_empty())
            && self.session.is_none()
        {
            on_session(session)?;
            self.session = Some(session.to_owned());
        }
        match value["type"].as_str() {
            Some("turn.completed") => {
                let usage = &value["usage"];
                if let (Some(input), Some(read), Some(output)) = (
                    num(usage, &["input_tokens"]),
                    num(usage, &["cached_input_tokens"]),
                    num(usage, &["output_tokens"]),
                ) {
                    let mut sum = |key: &str, add: u64| {
                        let old = self.tokens[key].as_u64().unwrap_or(0);
                        self.tokens[key] = json!(old.saturating_add(add));
                    };
                    sum("input", input);
                    sum("read", read);
                    sum(
                        "write",
                        num(usage, &["cache_write_input_tokens"]).unwrap_or(0),
                    );
                    sum("output", output);
                }
            }
            Some("item.completed") => {
                let item = &value["item"];
                if item["type"] == "agent_message"
                    && let Some(text) = item["text"].as_str()
                {
                    self.result = Some(text.to_owned());
                }
            }
            _ => {}
        }
        Ok(None)
    }
}

pub(super) fn collect(
    mut launch: Launch,
    seconds: u64,
    log: &Path,
    on_session: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Exec> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut events = Events::new();
    let mut error = None;
    let mut timed_out = false;
    let exit: Option<i32>;
    let mut bytes = 0usize;
    loop {
        while let Ok(line) = launch.stdout.try_recv() {
            bytes = bytes.saturating_add(line.len());
            append(log, &line);
            if bytes > READ_CAP {
                error.get_or_insert("turn output exceeds the limit".into());
                kill_group(&mut launch.child);
                break;
            }
            match events.feed(&line, on_session) {
                Ok(Some(message)) => {
                    error.get_or_insert(message);
                }
                Ok(None) => {}
                Err(e) => {
                    error.get_or_insert(e.to_string());
                    kill_group(&mut launch.child);
                    break;
                }
            }
        }
        while let Ok(line) = launch.stderr.try_recv() {
            append(log, &line);
        }
        if Instant::now() >= deadline {
            timed_out = true;
            kill_group(&mut launch.child);
        }
        if let Some(status) = launch.child.try_wait()? {
            exit = status.code();
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let drain = Instant::now() + Duration::from_secs(2);
    while Instant::now() < drain {
        let mut left = false;
        match launch.stdout.try_recv() {
            Ok(line) => {
                append(log, &line);
                let _ = events.feed(&line, on_session);
                left = true;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {}
        }
        match launch.stderr.try_recv() {
            Ok(line) => {
                append(log, &line);
                left = true;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {}
        }
        if !left {
            break;
        }
    }
    for handle in launch.readers {
        let _ = handle.join();
    }
    Ok(Exec {
        session: events.session,
        tokens: events.tokens,
        result: events.result,
        exit,
        timed_out,
        error,
    })
}
