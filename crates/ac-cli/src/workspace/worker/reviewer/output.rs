use super::record::Tokens;
use ac_agents::worker::ReviewerKind;
use serde_json::Value;
use std::{
    io::Read,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

pub(super) const STDOUT_CAP: usize = 8 * 1024 * 1024;
pub(super) const STDERR_CAP: usize = 256 * 1024;
pub(super) const RESULT_CAP: usize = 1024 * 1024;

#[derive(Debug, Default)]
pub(super) struct Exec {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit: Option<i32>,
    pub timed_out: bool,
    pub over_limit: bool,
    /// A pipe stayed open after the group was ended, so the output may be partial.
    pub drain_incomplete: bool,
    pub spawn_error: Option<String>,
}

fn drain<R: Read + Send + 'static>(
    mut reader: R,
    cap: usize,
    over: Arc<AtomicBool>,
    tx: mpsc::Sender<Vec<u8>>,
) {
    let mut bytes = Vec::new();
    let mut seen = 0usize;
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                seen = seen.saturating_add(n);
                if seen > cap {
                    over.store(true, Ordering::Relaxed);
                    continue;
                }
                bytes.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    let _ = tx.send(bytes);
}

fn kill_group(child: &mut std::process::Child) {
    if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
}

pub(super) fn run(mut command: Command, seconds: u64) -> Exec {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.process_group(0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Exec {
                spawn_error: Some(format!("검토자 CLI를 시작할 수 없음: {error}")),
                ..Exec::default()
            };
        }
    };
    let over = Arc::new(AtomicBool::new(false));
    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    if let Some(pipe) = stdout {
        let over = over.clone();
        std::thread::spawn(move || drain(pipe, STDOUT_CAP, over, out_tx));
    }
    if let Some(pipe) = stderr {
        let over = over.clone();
        std::thread::spawn(move || drain(pipe, STDERR_CAP, over, err_tx));
    }
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut timed_out = false;
    let mut exit = None;
    loop {
        if over.load(Ordering::Relaxed) {
            kill_group(&mut child);
            exit = child.wait().ok().and_then(|s| s.code());
            break;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            kill_group(&mut child);
            exit = child.wait().ok().and_then(|s| s.code());
            break;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                // A helper left in the group must not act after the receipt or hold the pipes.
                kill_group(&mut child);
                exit = status.code();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => {
                kill_group(&mut child);
                break;
            }
        }
    }
    let until = Instant::now() + Duration::from_secs(2);
    let stdout = out_rx.recv_timeout(until.saturating_duration_since(Instant::now()));
    let stderr = err_rx.recv_timeout(until.saturating_duration_since(Instant::now()));
    Exec {
        drain_incomplete: stdout.is_err() || stderr.is_err(),
        stdout: stdout.unwrap_or_default(),
        stderr: stderr.unwrap_or_default(),
        exit,
        timed_out,
        over_limit: over.load(Ordering::Relaxed),
        spawn_error: None,
    }
}

#[derive(Debug)]
pub(super) struct Parsed {
    pub session: String,
    pub model: String,
    pub tokens: Tokens,
    pub result: String,
}

fn text(bytes: &[u8]) -> Result<String, String> {
    String::from_utf8(bytes.to_vec()).map_err(|_| "검토자 출력이 UTF-8이 아님".into())
}

fn error_event(value: &Value) -> Option<String> {
    let kind = value["type"].as_str().unwrap_or_default();
    if !matches!(kind, "error" | "turn.failed" | "failed") {
        return None;
    }
    let message = value["error"]["message"]
        .as_str()
        .or_else(|| value["error"].as_str())
        .or_else(|| value["message"].as_str())
        .or_else(|| value["error"]["type"].as_str())
        .unwrap_or("검토자 CLI 오류 이벤트");
    Some(message.to_owned())
}

fn json_lines(stdout: &str) -> Result<Vec<Value>, String> {
    let mut events = Vec::new();
    for (index, line) in stdout.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .map_err(|e| format!("출력 해석 실패: {}번째 줄이 JSON이 아님 ({e})", index + 1))?;
        if let Some(message) = error_event(&value) {
            return Err(format!("검토자 CLI 오류 이벤트: {message}"));
        }
        events.push(value);
    }
    if events.is_empty() {
        return Err("검토자 출력에 구조화된 이벤트가 없음".into());
    }
    Ok(events)
}

fn num(value: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_u64))
}

fn add_tokens(total: &mut Tokens, input: u64, read: u64, write: u64, output: u64) {
    let bump = |slot: &mut Option<u64>, n: u64| {
        *slot = Some(slot.unwrap_or(0).saturating_add(n));
    };
    bump(&mut total.input, input);
    bump(&mut total.read, read);
    bump(&mut total.write, write);
    bump(&mut total.output, output);
}

fn read_last_message(path: &Path) -> Result<String, String> {
    let Ok(file) = std::fs::File::open(path) else {
        return Ok(String::new());
    };
    let mut bytes = Vec::new();
    file.take((RESULT_CAP + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("마지막 메시지 읽기 실패: {e}"))?;
    if bytes.len() > RESULT_CAP {
        return Err("검토자 결과가 1MiB 한도를 넘음".into());
    }
    String::from_utf8(bytes).map_err(|_| "마지막 메시지가 UTF-8이 아님".into())
}

fn parse_events(
    stdout: &str,
    last_message: Option<&Path>,
    fallback_model: Option<&str>,
) -> Result<Parsed, String> {
    let events = json_lines(stdout)?;
    let mut session = None;
    let mut model = None;
    let mut tokens = Tokens::default();
    let mut usage = false;
    let mut texts = Vec::new();
    for event in &events {
        if let Some(value) = event["thread_id"]
            .as_str()
            .or_else(|| event["thread"]["id"].as_str())
        {
            session = Some(value.to_owned());
        }
        if let Some(value) = event["model"].as_str() {
            model = Some(value.to_owned());
        }
        match event["type"].as_str() {
            Some("turn.completed") => {
                let u = &event["usage"];
                if !u.is_object() {
                    return Err("이벤트 스트림 토큰 usage 누락".into());
                }
                let input = num(u, &["input_tokens"]).ok_or("usage input_tokens 누락")?;
                let read =
                    num(u, &["cached_input_tokens"]).ok_or("usage cached_input_tokens 누락")?;
                let write = num(u, &["cache_write_input_tokens"]).unwrap_or(0);
                let output = num(u, &["output_tokens"]).ok_or("usage output_tokens 누락")?;
                add_tokens(&mut tokens, input, read, write, output);
                usage = true;
            }
            Some("item.completed") => {
                let item = &event["item"];
                if item["type"].as_str() == Some("agent_message")
                    && let Some(value) = item["text"].as_str()
                {
                    texts.push(value.to_owned());
                }
            }
            _ => {}
        }
    }
    let session = session
        .filter(|s| !s.trim().is_empty())
        .ok_or("이벤트 스트림 세션 ID 누락")?;
    if !usage {
        return Err("완료 토큰 usage 없음".into());
    }
    let mut result = match last_message {
        Some(path) => read_last_message(path)?,
        None => String::new(),
    };
    if result.trim().is_empty() {
        result = texts.join("\n");
    }
    if result.trim().is_empty() {
        return Err("이벤트 스트림 결과 원문 누락".into());
    }
    if result.len() > RESULT_CAP {
        return Err("검토자 결과가 1MiB 한도를 넘음".into());
    }
    result = result.trim_end_matches('\n').to_owned();
    let model = model
        .or_else(|| fallback_model.map(str::to_owned))
        .filter(|m| !m.trim().is_empty())
        .ok_or("이벤트 스트림 모델 누락")?;
    Ok(Parsed {
        session,
        model,
        tokens,
        result,
    })
}

fn parse_opencode(stdout: &str, fallback_model: Option<&str>) -> Result<Parsed, String> {
    let events = json_lines(stdout)?;
    let mut session = None;
    let mut model = None;
    let mut tokens = Tokens::default();
    let mut finish = false;
    let mut texts = Vec::new();
    for event in &events {
        if let Some(value) = event["sessionID"]
            .as_str()
            .or_else(|| event["session_id"].as_str())
        {
            session = Some(value.to_owned());
        }
        if let Some(value) = event["model"].as_str() {
            model = Some(value.to_owned());
        }
        if event["type"].as_str() == Some("step_finish") {
            let u = &event["part"]["tokens"];
            if !u.is_object() {
                return Err("OpenCode step_finish 토큰 누락".into());
            }
            let input = num(u, &["input"]).ok_or("OpenCode 토큰 input 누락")?;
            let output = num(u, &["output"]).ok_or("OpenCode 토큰 output 누락")?;
            let read = num(&u["cache"], &["read"]).ok_or("OpenCode 토큰 cache.read 누락")?;
            let write = num(&u["cache"], &["write"]).ok_or("OpenCode 토큰 cache.write 누락")?;
            add_tokens(&mut tokens, input, read, write, output);
            finish = true;
        }
        if event["type"].as_str() == Some("text")
            && let Some(value) = event["part"]["text"].as_str()
        {
            texts.push(value.to_owned());
        }
    }
    if !finish {
        return Err("OpenCode 완료 step_finish 이벤트 없음".into());
    }
    let session = session
        .filter(|s| !s.trim().is_empty())
        .ok_or("OpenCode 세션 ID 누락")?;
    let result = texts.join("\n");
    if result.trim().is_empty() {
        return Err("OpenCode 결과 원문 누락".into());
    }
    if result.len() > RESULT_CAP {
        return Err("검토자 결과가 1MiB 한도를 넘음".into());
    }
    let model = model
        .or_else(|| fallback_model.map(str::to_owned))
        .filter(|m| !m.trim().is_empty())
        .ok_or("OpenCode 모델 누락")?;
    Ok(Parsed {
        session,
        model,
        tokens,
        result,
    })
}

fn single_counts(u: &Value) -> Option<[u64; 4]> {
    Some([
        num(u, &["input_tokens", "inputTokens"])?,
        num(u, &["cache_read_input_tokens", "cacheReadInputTokens"])?,
        num(
            u,
            &["cache_creation_input_tokens", "cacheCreationInputTokens"],
        )?,
        num(u, &["output_tokens", "outputTokens"])?,
    ])
}

fn parse_single_json(stdout: &str, fallback_model: Option<&str>) -> Result<Parsed, String> {
    let value: Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("출력 해석 실패: 단일 JSON이 아님 ({e})"))?;
    if value["is_error"].as_bool() == Some(true)
        || value["subtype"]
            .as_str()
            .is_some_and(|s| s.starts_with("error"))
    {
        let message = value["result"]
            .as_str()
            .or_else(|| value["error"].as_str())
            .unwrap_or("CLI 오류");
        return Err(format!("검토자 CLI 오류: {message}"));
    }
    let result = value["result"]
        .as_str()
        .ok_or("단일 JSON result 필드 누락")?
        .to_owned();
    if result.trim().is_empty() {
        return Err("단일 JSON 결과 원문 누락".into());
    }
    if result.len() > RESULT_CAP {
        return Err("검토자 결과가 1MiB 한도를 넘음".into());
    }
    let session = value["session_id"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("단일 JSON 세션 ID 누락")?
        .to_owned();
    let mut model = value["model"]
        .as_str()
        .filter(|m| !m.trim().is_empty())
        .map(str::to_owned);
    let tokens = if value["usage"].is_object() {
        let [input, read, write, output] =
            single_counts(&value["usage"]).ok_or("usage 필수 토큰 필드 누락")?;
        Tokens {
            input: Some(input),
            read: Some(read),
            write: Some(write),
            output: Some(output),
        }
    } else if let Some(usage) = value["modelUsage"].as_object().filter(|m| !m.is_empty()) {
        let mut tokens = Tokens::default();
        for (name, entry) in usage {
            model.get_or_insert_with(|| name.clone());
            let [input, read, write, output] =
                single_counts(entry).ok_or("modelUsage 토큰 필드 누락")?;
            add_tokens(&mut tokens, input, read, write, output);
        }
        tokens
    } else {
        return Err("단일 JSON 토큰 usage 누락".into());
    };
    let model = model
        .or_else(|| fallback_model.map(str::to_owned))
        .filter(|m| !m.trim().is_empty())
        .ok_or("단일 JSON 모델 누락")?;
    Ok(Parsed {
        session,
        model,
        tokens,
        result,
    })
}

pub(super) fn parse(
    agent: &str,
    stdout: &[u8],
    last_message: Option<&Path>,
    fallback_model: Option<&str>,
) -> Result<Parsed, String> {
    let stdout = text(stdout)?;
    let kind = ac_agents::worker::worker(agent)
        .and_then(|worker| worker.reviewer_kind())
        .ok_or_else(|| format!("지원하지 않는 검토자 CLI: {agent}"))?;
    match kind {
        ReviewerKind::JsonLines => parse_events(&stdout, last_message, fallback_model),
        ReviewerKind::StreamJson => parse_opencode(&stdout, fallback_model),
        ReviewerKind::SingleJson => parse_single_json(&stdout, fallback_model),
    }
}

pub(super) fn stderr_tail(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}
