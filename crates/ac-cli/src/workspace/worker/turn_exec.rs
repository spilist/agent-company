use super::Result;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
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

struct Log {
    file: Option<File>,
}

impl Log {
    fn open(path: &Path) -> Self {
        Self {
            file: OpenOptions::new().create(true).append(true).open(path).ok(),
        }
    }

    fn line(&mut self, line: &str) {
        if let Some(file) = &mut self.file {
            let _ = writeln!(file, "{line}");
        }
    }
}

#[derive(Default)]
struct LineBuffer {
    pending: Vec<u8>,
}

fn trim_ascii(bytes: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &bytes[start..end]
}

impl LineBuffer {
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(position) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = self.pending.drain(..=position).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            lines.push(String::from_utf8_lossy(&line).into_owned());
        }
        lines
    }

    fn take_complete_json(&mut self) -> Option<String> {
        let trimmed = trim_ascii(&self.pending);
        if trimmed.first() != Some(&b'{') || trimmed.last() != Some(&b'}') {
            return None;
        }
        serde_json::from_slice::<Value>(trimmed).ok()?;
        let line = String::from_utf8_lossy(trimmed).into_owned();
        self.pending.clear();
        Some(line)
    }

    fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let mut line = std::mem::take(&mut self.pending);
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if trim_ascii(&line).is_empty() {
            return None;
        }
        Some(String::from_utf8_lossy(&line).into_owned())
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

struct Collector<'a> {
    events: Events,
    stdout: LineBuffer,
    stderr: LineBuffer,
    log: Log,
    on_session: &'a mut dyn FnMut(&str) -> Result<()>,
    error: Option<String>,
    bytes: usize,
    limit_hit: bool,
    fatal: bool,
}

impl Collector<'_> {
    fn record_error(&mut self, error: String, fatal: bool) {
        self.error.get_or_insert(error);
        if fatal {
            self.fatal = true;
        }
    }

    fn feed_line(&mut self, line: &str, stdout: bool, drain: bool) {
        if line.trim().is_empty() {
            return;
        }
        self.log.line(line);
        if !stdout {
            return;
        }
        let fatal = !drain;
        match self.events.feed(line, self.on_session) {
            Ok(Some(message)) => self.record_error(message, fatal),
            Ok(None) => {}
            Err(error) => self.record_error(error.to_string(), true),
        }
    }

    fn feed_trailing(&mut self, line: String, stdout: bool, eof: bool) {
        if line.trim().is_empty() {
            return;
        }
        self.log.line(&line);
        if !stdout {
            return;
        }
        if !eof && serde_json::from_slice::<Value>(line.as_bytes()).is_err() {
            return;
        }
        match self.events.feed(&line, self.on_session) {
            Ok(Some(message)) => self.record_error(message, true),
            Ok(None) => {}
            Err(error) => self.record_error(error.to_string(), true),
        }
    }

    fn pump<R: Read>(
        &mut self,
        pipe: &mut R,
        buf: &mut [u8],
        stdout: bool,
        drain: bool,
        cap: usize,
    ) -> io::Result<(bool, usize)> {
        loop {
            match pipe.read(buf) {
                Ok(0) => {
                    let trailing = if stdout {
                        self.stdout.finish()
                    } else {
                        self.stderr.finish()
                    };
                    if let Some(line) = trailing {
                        self.feed_trailing(line, stdout, true);
                    }
                    return Ok((false, 0));
                }
                Ok(n) => {
                    if self.bytes.saturating_add(n) > cap {
                        self.limit_hit = true;
                        self.record_error("turn output exceeds the limit".into(), true);
                        return Ok((true, 0));
                    }
                    self.bytes += n;
                    let lines = if stdout {
                        self.stdout.push(&buf[..n])
                    } else {
                        self.stderr.push(&buf[..n])
                    };
                    for line in lines {
                        self.feed_line(&line, stdout, drain);
                    }
                    if stdout {
                        while let Some(line) = self.stdout.take_complete_json() {
                            self.feed_line(&line, true, drain);
                        }
                    }
                    return Ok((true, n));
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok((true, 0)),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
    }
}

pub(super) fn collect(
    launch: Launch,
    seconds: u64,
    log: &Path,
    on_session: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Exec> {
    collect_with(launch, Limits::new(seconds), log, on_session)
}

pub(super) fn collect_with(
    mut launch: Launch,
    limits: Limits,
    log: &Path,
    on_session: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Exec> {
    let mut stdout = match launch.child.stdout.take() {
        Some(pipe) => pipe,
        None => {
            kill_and_reap(&mut launch.child, launch.pid, limits.kill_grace);
            return Err("Turn stdout is unavailable".into());
        }
    };
    let mut stderr = match launch.child.stderr.take() {
        Some(pipe) => pipe,
        None => {
            kill_and_reap(&mut launch.child, launch.pid, limits.kill_grace);
            return Err("Turn stderr is unavailable".into());
        }
    };
    if let Err(error) = nonblocking(&stdout).and_then(|()| nonblocking(&stderr)) {
        kill_and_reap(&mut launch.child, launch.pid, limits.kill_grace);
        return Err(format!("Could not set turn output nonblocking: {error}").into());
    }
    let deadline = Instant::now() + Duration::from_secs(limits.seconds);
    let mut collector = Collector {
        events: Events::new(),
        stdout: LineBuffer::default(),
        stderr: LineBuffer::default(),
        log: Log::open(log),
        on_session,
        error: None,
        bytes: 0,
        limit_hit: false,
        fatal: false,
    };
    let mut buf = vec![0u8; limits.read_size.max(1)];
    let mut stdout_open = true;
    let mut stderr_open = true;
    let mut timed_out = false;
    let mut killed = false;
    let mut discard = false;
    let mut kill_deadline: Option<Instant> = None;
    let mut exited = false;
    loop {
        let mut progressed = false;
        if !discard {
            if stdout_open {
                match collector.pump(&mut stdout, &mut buf, true, false, limits.read_cap) {
                    Ok((open, read)) => {
                        stdout_open = open;
                        progressed |= read > 0;
                    }
                    Err(error) => {
                        collector.record_error(format!("Turn stdout read failed: {error}"), true)
                    }
                }
            }
            if stderr_open {
                match collector.pump(&mut stderr, &mut buf, false, false, limits.read_cap) {
                    Ok((open, read)) => {
                        stderr_open = open;
                        progressed |= read > 0;
                    }
                    Err(error) => {
                        collector.record_error(format!("Turn stderr read failed: {error}"), true)
                    }
                }
            }
            if collector.fatal || collector.limit_hit {
                discard = true;
                if !killed {
                    kill_group_pid(launch.pid);
                    killed = true;
                    kill_deadline = Some(Instant::now() + limits.kill_grace);
                }
            }
        }
        if !timed_out && Instant::now() >= deadline {
            timed_out = true;
            discard = true;
            if !killed {
                kill_group_pid(launch.pid);
                killed = true;
                kill_deadline = Some(Instant::now() + limits.kill_grace);
            }
        }
        if leader_exited(launch.pid) {
            exited = true;
            break;
        }
        if killed && kill_deadline.is_some_and(|until| Instant::now() >= until) {
            collector.record_error("Turn child did not exit after kill".into(), true);
            discard = true;
            break;
        }
        if !progressed {
            std::thread::sleep(POLL_SLEEP);
        }
    }
    if !discard {
        let drain_deadline = Instant::now() + limits.drain_grace;
        loop {
            if !timed_out && Instant::now() >= deadline {
                timed_out = true;
                discard = true;
                if !killed {
                    kill_group_pid(launch.pid);
                    killed = true;
                    kill_deadline = Some(Instant::now() + limits.kill_grace);
                }
                break;
            }
            let mut progressed = false;
            if stdout_open {
                match collector.pump(&mut stdout, &mut buf, true, true, limits.read_cap) {
                    Ok((open, read)) => {
                        stdout_open = open;
                        progressed |= read > 0;
                    }
                    Err(error) => {
                        collector.record_error(format!("Turn stdout read failed: {error}"), true)
                    }
                }
            }
            if stderr_open {
                match collector.pump(&mut stderr, &mut buf, false, true, limits.read_cap) {
                    Ok((open, read)) => {
                        stderr_open = open;
                        progressed |= read > 0;
                    }
                    Err(error) => {
                        collector.record_error(format!("Turn stderr read failed: {error}"), true)
                    }
                }
            }
            if collector.fatal || collector.limit_hit {
                discard = true;
                if !killed {
                    kill_group_pid(launch.pid);
                    killed = true;
                    kill_deadline = Some(Instant::now() + limits.kill_grace);
                }
                break;
            }
            if (!stdout_open && !stderr_open) || Instant::now() >= drain_deadline {
                break;
            }
            if !progressed {
                std::thread::sleep(POLL_SLEEP);
            }
        }
        if !discard {
            if stdout_open && let Some(line) = collector.stdout.finish() {
                collector.feed_trailing(line, true, false);
            }
            if stderr_open && let Some(line) = collector.stderr.finish() {
                collector.feed_trailing(line, false, false);
            }
            if (stdout_open || stderr_open || collector.fatal || collector.limit_hit) && !killed {
                kill_group_pid(launch.pid);
                killed = true;
                kill_deadline = Some(Instant::now() + limits.kill_grace);
            }
        }
    }
    if !exited && !killed {
        kill_group_pid(launch.pid);
        kill_deadline = Some(Instant::now() + limits.kill_grace);
    }
    if kill_deadline.is_none() && (collector.fatal || collector.limit_hit) {
        kill_deadline = Some(Instant::now() + limits.kill_grace);
    }
    let reap_deadline = kill_deadline.unwrap_or_else(|| Instant::now() + limits.kill_grace);
    let exit = loop {
        match launch.child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() >= reap_deadline => {
                collector.record_error("Turn child did not exit after kill".into(), true);
                break None;
            }
            Ok(None) => std::thread::sleep(POLL_SLEEP),
            Err(error) => {
                collector.record_error(format!("Waiting for turn child failed: {error}"), true);
                break None;
            }
        }
    };
    drop(stdout);
    drop(stderr);
    Ok(Exec {
        session: collector.events.session,
        tokens: collector.events.tokens,
        result: collector.events.result,
        exit,
        timed_out,
        error: collector.error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::{fs::PermissionsExt, process::CommandExt},
        process::{Command, Stdio},
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        time::Instant,
    };

    #[derive(Default)]
    struct Guard(Vec<u32>);

    impl Guard {
        fn add(&mut self, pid: u32) {
            self.0.push(pid);
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            for pid in &self.0 {
                if alive(*pid) {
                    kill_group_pid(*pid);
                }
            }
        }
    }

    fn alive(pid: u32) -> bool {
        let Ok(text) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
            return false;
        };
        let state = text
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .unwrap_or_default();
        state != "Z"
    }

    fn wait_dead(pid: u32) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if !alive(pid) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!alive(pid), "process {pid} still alive");
    }

    fn spawn(mut command: Command) -> Launch {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let child = command.spawn().unwrap();
        let pid = child.id();
        let start = process_start(pid);
        Launch { child, pid, start }
    }

    fn collect_bounded<F>(
        launch: Launch,
        limits: Limits,
        log: &Path,
        timeout: Duration,
        mut on_session: F,
    ) -> (Exec, Duration)
    where
        F: FnMut(&str) -> Result<()> + Send + 'static,
    {
        let log = log.to_path_buf();
        let (tx, rx) = mpsc::channel();
        let start = Instant::now();
        let handle = std::thread::spawn(move || {
            let result = collect_with(launch, limits, &log, &mut on_session)
                .map(|exec| (exec, start.elapsed()))
                .map_err(|error| error.to_string());
            let _ = tx.send(result);
        });
        match rx.recv_timeout(timeout) {
            Ok(Ok(result)) => {
                handle.join().unwrap();
                result
            }
            Ok(Err(error)) => {
                let _ = handle.join();
                panic!("collect failed: {error}");
            }
            Err(_) => panic!("collect did not finish within {timeout:?}"),
        }
    }

    fn python(dir: &Path, script: &str, args: &[&str]) -> Command {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let path = dir.join(format!(
            "scenario-{}.py",
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let text = format!("#!{}\n{script}", concat!("/", "usr/bin/python3"));
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let mut command = Command::new(path);
        command.args(args);
        command
    }

    fn limits() -> Limits {
        Limits {
            seconds: 5,
            read_cap: READ_CAP,
            drain_grace: Duration::from_millis(250),
            kill_grace: Duration::from_secs(2),
            read_size: 1024,
        }
    }

    #[test]
    fn continuous_stderr_reaches_the_deadline_and_keeps_stdout_events() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let launch = spawn(python(
            dir.path(),
            r#"import json, sys, time
print(json.dumps({"thread_id":"sess-cont"}), flush=True)
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"before-loop"}}), flush=True)
while True:
    sys.stderr.write("noise-line\n")
    sys.stderr.flush()
    time.sleep(0.001)
"#,
            &[],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let pid = launch.pid;
        let mut limit = limits();
        limit.seconds = 1;
        let (exec, elapsed) =
            collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
        assert!(exec.timed_out, "{:?}", exec.error);
        assert_eq!(exec.session.as_deref(), Some("sess-cont"));
        assert_eq!(exec.result.as_deref(), Some("before-loop"));
        assert!(elapsed < Duration::from_secs(4), "{elapsed:?}");
        wait_dead(pid);
    }

    #[test]
    fn surviving_same_group_outputter_returns_bounded_and_is_cleaned_up() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let pid_file = dir.path().join("survivor.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-surv"}), flush=True)
p = subprocess.Popen(["/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"survived-report"}}), flush=True)
"#,
            &[pid_file.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let (exec, elapsed) =
            collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
        let survivor: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(survivor);
        assert_eq!(exec.exit, Some(0));
        assert!(!exec.timed_out);
        assert!(exec.error.is_none(), "{:?}", exec.error);
        assert_eq!(exec.result.as_deref(), Some("survived-report"));
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(survivor);
    }

    #[test]
    fn escaped_setsid_outputter_returns_bounded_and_is_not_chased() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let pid_file = dir.path().join("escaped.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-escape"}), flush=True)
p = subprocess.Popen(["setsid", "/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"escaped-report"}}), flush=True)
"#,
            &[pid_file.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let (exec, elapsed) =
            collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
        let escaped: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(escaped);
        assert_eq!(exec.exit, Some(0));
        assert!(!exec.timed_out);
        assert!(exec.error.is_none(), "{:?}", exec.error);
        assert_eq!(exec.result.as_deref(), Some("escaped-report"));
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        assert!(alive(escaped), "escaped child should not be chased");
    }

    #[test]
    fn cleanup_spares_an_unrelated_same_user_process_group() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let mut guard = Guard::default();
        let mut decoy_command = python(dir.path(), "import time; time.sleep(5)", &[]);
        decoy_command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let mut decoy = decoy_command.spawn().unwrap();
        let decoy_pid = decoy.id();
        guard.add(decoy_pid);
        let pid_file = dir.path().join("survivor.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-decoy"}), flush=True)
p = subprocess.Popen(["/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
            &[pid_file.to_str().unwrap()],
        ));
        guard.add(launch.pid);
        let (exec, elapsed) =
            collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
        let survivor: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(survivor);
        assert_eq!(exec.exit, Some(0));
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(survivor);
        assert!(alive(decoy_pid), "decoy process group must survive");
        let _ = decoy.kill();
        let _ = decoy.wait();
    }

    #[test]
    fn a_complete_json_event_without_a_newline_is_fed_while_running() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let marker = dir.path().join("marker");
        let launch = spawn(python(
            dir.path(),
            r#"import json, os, sys, time
sys.stdout.write(json.dumps({"thread_id":"sess-marker"}))
sys.stdout.flush()
for _ in range(100):
    if os.path.exists(sys.argv[1]):
        break
    time.sleep(0.05)
else:
    sys.exit(2)
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"after-marker"}}), flush=True)
"#,
            &[marker.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let marker_path = marker.clone();
        let (exec, elapsed) = collect_bounded(
            launch,
            limits(),
            &log,
            Duration::from_secs(8),
            move |session| {
                assert_eq!(session, "sess-marker");
                fs::write(&marker_path, b"seen")?;
                Ok(())
            },
        );
        assert_eq!(exec.exit, Some(0));
        assert!(exec.error.is_none(), "{:?}", exec.error);
        assert_eq!(exec.session.as_deref(), Some("sess-marker"));
        assert_eq!(exec.result.as_deref(), Some("after-marker"));
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    }

    #[test]
    fn no_newline_final_event_split_across_reads_keeps_text_and_exact_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let launch = spawn(python(
            dir.path(),
            r#"import json, sys
sys.stdout.reconfigure(encoding="utf-8")
print(json.dumps({"thread_id":"sess-split"}), flush=True)
text = "Ω" + "a" * 9000 + "끝"
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":text}}, ensure_ascii=False), flush=True)
sys.stdout.write(json.dumps({"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":5,"output_tokens":2}}))
sys.stdout.flush()
"#,
            &[],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let mut limit = limits();
        limit.read_size = 64;
        let (exec, elapsed) =
            collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
        let expected = format!("Ω{}끝", "a".repeat(9000));
        assert_eq!(exec.exit, Some(0));
        assert!(exec.error.is_none(), "{:?}", exec.error);
        assert_eq!(exec.session.as_deref(), Some("sess-split"));
        assert_eq!(exec.result.as_deref(), Some(expected.as_str()));
        assert_eq!(
            exec.tokens,
            json!({"input":10,"read":5,"write":0,"output":2})
        );
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    }

    #[test]
    fn a_no_newline_final_event_callback_error_is_recorded_and_the_group_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let launch = spawn(python(
            dir.path(),
            r#"import json, sys, time
sys.stdout.write(json.dumps({"thread_id":"sess-callback"}))
sys.stdout.flush()
time.sleep(5)
"#,
            &[],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let pid = launch.pid;
        let (exec, elapsed) =
            collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| {
                Err("callback boom".into())
            });
        assert!(
            exec.error
                .as_deref()
                .is_some_and(|error| error.contains("callback boom")),
            "{:?}",
            exec.error
        );
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(pid);
    }

    #[test]
    fn a_malformed_complete_line_during_drain_is_recorded_and_kills_the_group() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let pid_file = dir.path().join("side.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-drain"}), flush=True)
p = subprocess.Popen([sys.executable, "-u", "-c",
    "import sys,time; time.sleep(0.1); sys.stdout.write('not json\\n'); sys.stdout.flush(); time.sleep(5)"],
    stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
            &[pid_file.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let mut limit = limits();
        limit.drain_grace = Duration::from_secs(1);
        let (exec, elapsed) =
            collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
        let side: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(side);
        assert!(
            exec.error
                .as_deref()
                .is_some_and(|error| error.contains("not JSON")),
            "{:?}",
            exec.error
        );
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(side);
    }

    #[test]
    fn a_streaming_survivor_hits_the_cap_during_drain_and_returns_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let pid_file = dir.path().join("stream.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-cap"}), flush=True)
p = subprocess.Popen([sys.executable, "-u", "-c",
    "import json,sys,time\ntime.sleep(0.05)\nwhile True:\n sys.stdout.write(json.dumps({'pad':'x'*1000})+'\\n'); sys.stdout.flush()"],
    stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
            &[pid_file.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let mut limit = limits();
        limit.read_cap = 4096;
        limit.drain_grace = Duration::from_secs(2);
        let (exec, elapsed) =
            collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
        let side: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(side);
        assert!(
            exec.error
                .as_deref()
                .is_some_and(|error| error.contains("exceeds the limit")),
            "{:?}",
            exec.error
        );
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(side);
    }

    #[test]
    fn live_output_cap_kills_the_group_and_returns_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let launch = spawn(python(
            dir.path(),
            r#"import json, sys
print(json.dumps({"thread_id":"sess-livecap"}), flush=True)
while True:
    print(json.dumps({"pad": "x" * 1000}), flush=True)
"#,
            &[],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let pid = launch.pid;
        let mut limit = limits();
        limit.read_cap = 4096;
        let (exec, elapsed) =
            collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
        assert!(
            exec.error
                .as_deref()
                .is_some_and(|error| error.contains("exceeds the limit")),
            "{:?}",
            exec.error
        );
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(pid);
    }

    #[test]
    fn a_truncated_fragment_at_non_eof_grace_does_not_set_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let pid_file = dir.path().join("hold.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-trunc"}), flush=True)
sys.stdout.write('{"type":"item')
sys.stdout.flush()
p = subprocess.Popen(["/bin/sleep", "5"], stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
            &[pid_file.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let (exec, elapsed) =
            collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
        let holder: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(holder);
        assert_eq!(exec.exit, Some(0));
        assert!(!exec.timed_out);
        assert!(exec.error.is_none(), "{:?}", exec.error);
        assert_eq!(exec.session.as_deref(), Some("sess-trunc"));
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(holder);
    }

    #[test]
    fn a_late_final_event_after_leader_exit_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-late"}), flush=True)
subprocess.Popen([sys.executable, "-u", "-c",
    "import json,sys,time; time.sleep(0.15); print(json.dumps({'type':'item.completed','item':{'type':'agent_message','text':'late-event'}}), flush=True)"],
    stdout=sys.stdout, stderr=sys.stderr)
"#,
            &[],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let mut limit = limits();
        limit.drain_grace = Duration::from_secs(1);
        let (exec, elapsed) =
            collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
        assert_eq!(exec.exit, Some(0));
        assert!(!exec.timed_out);
        assert!(exec.error.is_none(), "{:?}", exec.error);
        assert_eq!(exec.result.as_deref(), Some("late-event"));
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    }

    #[test]
    fn a_same_group_descendant_that_closed_the_pipes_survives_a_clean_eof() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let pid_file = dir.path().join("closed.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
print(json.dumps({"thread_id":"sess-closed"}), flush=True)
p = subprocess.Popen(["/bin/sleep", "5"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"clean-eof"}}), flush=True)
"#,
            &[pid_file.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let (exec, elapsed) =
            collect_bounded(launch, limits(), &log, Duration::from_secs(8), |_| Ok(()));
        let side: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(side);
        assert_eq!(exec.exit, Some(0));
        assert!(!exec.timed_out);
        assert!(exec.error.is_none(), "{:?}", exec.error);
        assert_eq!(exec.result.as_deref(), Some("clean-eof"));
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
        assert!(
            alive(side),
            "a same-group descendant that closed pipes is not killed on clean EOF"
        );
    }

    #[test]
    fn a_drain_callback_error_is_recorded_and_kills_the_group() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let pid_file = dir.path().join("cb.pid");
        let launch = spawn(python(
            dir.path(),
            r#"import json, subprocess, sys
p = subprocess.Popen([sys.executable, "-u", "-c",
    "import sys,time; time.sleep(0.1); sys.stdout.write('{\"thread_id\":\"sess-drain-cb\"}'); sys.stdout.flush(); time.sleep(5)"],
    stdout=sys.stdout, stderr=sys.stderr)
with open(sys.argv[1], "w") as f:
    f.write(str(p.pid))
"#,
            &[pid_file.to_str().unwrap()],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let mut limit = limits();
        limit.drain_grace = Duration::from_secs(1);
        let (exec, elapsed) = collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| {
            Err("drain callback boom".into())
        });
        let side: u32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        guard.add(side);
        assert!(
            exec.error
                .as_deref()
                .is_some_and(|error| error.contains("drain callback boom")),
            "{:?}",
            exec.error
        );
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
        wait_dead(side);
    }

    #[test]
    fn a_timeout_discards_events_written_after_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("turn.log");
        let launch = spawn(python(
            dir.path(),
            r#"import json, sys, time
print(json.dumps({"thread_id":"sess-timeout"}), flush=True)
time.sleep(1.2)
print(json.dumps({"type":"item.completed","item":{"type":"agent_message","text":"after-deadline"}}), flush=True)
"#,
            &[],
        ));
        let mut guard = Guard::default();
        guard.add(launch.pid);
        let mut limit = limits();
        limit.seconds = 1;
        limit.drain_grace = Duration::from_millis(500);
        let (exec, elapsed) =
            collect_bounded(launch, limit, &log, Duration::from_secs(8), |_| Ok(()));
        assert!(exec.timed_out);
        assert_eq!(exec.session.as_deref(), Some("sess-timeout"));
        assert!(
            exec.result.is_none(),
            "post-deadline event must be discarded"
        );
        assert!(elapsed < Duration::from_secs(3), "{elapsed:?}");
    }
}
