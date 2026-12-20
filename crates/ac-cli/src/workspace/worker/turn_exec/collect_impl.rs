use super::{
    Exec, Launch, Limits, POLL_SLEEP, Result, kill_and_reap, kill_group_pid, leader_exited,
    nonblocking,
};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    time::{Duration, Instant},
};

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

pub(crate) fn collect(
    launch: Launch,
    seconds: u64,
    log: &Path,
    on_session: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Exec> {
    collect_with(launch, Limits::new(seconds), log, on_session)
}

pub(crate) fn collect_with(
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
