use super::{Result, generated::Act, overlord, window};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    process::Child,
    time::{Duration, Instant},
};

pub(super) fn run(
    child: &mut Child,
    token: &str,
    files: &Path,
    tree: &Path,
    record: &Value,
    prompt: &str,
) -> Result<()> {
    let mut input = child.stdin.take().ok_or("Missing ACP input")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("Missing ACP output")?);
    let mut rpc = |id: u32, method: &str, params: Value| -> Result<Value> {
        writeln!(
            input,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )?;
        loop {
            let mut line = String::new();
            if output.read_line(&mut line)? == 0 {
                return Err(format!("agy closed during {method}").into());
            }
            let mut reply: Value = serde_json::from_str(&line)?;
            if reply["jsonrpc"] != "2.0" || reply.get("error").is_some() {
                return Err(format!("agy rejected {method}").into());
            }
            if reply.get("id").is_none() && reply["method"].is_string() {
                if let Some(session) = reply["params"].get("sessionId")
                    && session != &params["sessionId"]
                {
                    return Err("Unexpected ACP session update".into());
                }
                if reply["params"]["update"]["sessionUpdate"] == "agent_message_chunk"
                    && let Some(text) = reply
                        .pointer("/params/update/content/text")
                        .and_then(Value::as_str)
                {
                    print!("{text}");
                }
                continue;
            }
            if reply["id"] != id
                || reply.get("method").is_some()
                || !reply["result"].is_object()
                || (params["sessionId"].is_string()
                    && reply["result"]
                        .get("sessionId")
                        .is_some_and(|session| session != &params["sessionId"]))
            {
                return Err("Unexpected agy ACP response".into());
            }
            return Ok(reply["result"].take());
        }
    };
    if rpc(
        1,
        "initialize",
        json!({"protocolVersion":1,"clientCapabilities":{}}),
    )?["protocolVersion"]
        != 1
    {
        return Err("Unsupported ACP protocol".into());
    }
    let new = rpc(2, "session/new", json!({"cwd":tree,"mcpServers":[]}))?;
    let session = new["sessionId"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("Missing agy session")?;
    if let Some(model) = record["model"].as_str() {
        rpc(
            3,
            "session/set_model",
            json!({"sessionId":session,"modelId":model}),
        )?;
    }
    let stream = await_registration(child, files, session)?;
    let path = files.join("acp-ready");
    let (launch, binding, signal) = crate::slots::with_claim(token, |_| -> Result<_> {
        let signal = fs::read(&path)?;
        let (pid, started, reported, binding): (u64, u64, String, (u64, u64)) =
            serde_json::from_slice(&signal)?;
        if pid != u64::from(child.id())
            || reported != session
            || read_generation(files) != Some(binding)
        {
            return Err("Changed ACP handoff".into());
        }
        let launch = Registration {
            pid,
            started,
            session: reported,
            stream,
        };
        launch.check(files, record, false)?;
        Ok((launch, binding, signal))
    })??;
    let (endpoint, key, base): (String, std::path::PathBuf, String) =
        serde_json::from_value(record["acp_check"].clone())?;
    launch.verify(&endpoint, &key, record, &base, binding)?;
    crate::slots::with_claim(token, |_| -> Result<()> {
        launch.check(files, record, false)?;
        if read_generation(files) != Some(binding) || fs::read(&path)? != signal {
            return Err("Changed ACP handoff".into());
        }
        Ok(fs::remove_file(path)?)
    })??;
    let result = rpc(
        4,
        "session/prompt",
        json!({"sessionId":session,"prompt":[{"type":"text","text":prompt}]}),
    )?;
    if result["stopReason"] != "end_turn" {
        return Err("agy did not finish its turn".into());
    }
    Ok(())
}

fn await_registration(child: &mut Child, files: &Path, session: &str) -> Result<UnixStream> {
    std::fs::set_permissions(files, std::fs::Permissions::from_mode(0o700))?;
    let listener = UnixListener::bind(files.join("acp"))?;
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(120);
    while Instant::now() < deadline {
        if child.try_wait()?.is_some() {
            return Err("agy exited before registration".into());
        }
        match listener.accept() {
            Ok((mut peer, _)) => {
                peer.set_nonblocking(false)?;
                peer.set_read_timeout(Some(Duration::from_secs(5)))?;
                if writeln!(peer, "{}", json!([child.id(), session])).is_err() {
                    continue;
                }
                let mut flag = [0];
                if peer.read_exact(&mut flag).is_ok() && flag == [1] && child.try_wait()?.is_none()
                {
                    return Ok(peer);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50))
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err("Timed out waiting for agy registration".into())
}

fn check_child(files: &Path, pid: u64) -> Result<()> {
    if fs::read_to_string(files.join("agent"))? != pid.to_string()
        || files.join("status").try_exists()?
        || files.join("exit").try_exists()?
    {
        return Err("Lost agy launch".into());
    }
    Ok(())
}

pub(super) struct Registration {
    session: String,
    started: u64,
    pid: u64,
    stream: UnixStream,
}

impl Registration {
    fn read(
        files: &Path,
        record: &Value,
        panes: &[overlord::Pane],
        child: Option<&str>,
    ) -> Option<Self> {
        let mut stream = UnixStream::connect(files.join("acp")).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
        let mut line = String::new();
        BufReader::new(&mut stream).read_line(&mut line).ok()?;
        let (pid, session): (u64, String) = serde_json::from_str(&line).ok()?;
        if child != Some(pid.to_string().as_str()) {
            return None;
        }
        let started = Self::start(record, panes, pid, &session)?;
        Some(Self {
            session,
            started,
            pid,
            stream,
        })
    }

    fn start(record: &Value, panes: &[overlord::Pane], pid: u64, session: &str) -> Option<u64> {
        let mut candidates = panes.iter().filter(|p| {
            json!(p.pane) == record["pane"]
                || p.pid == pid
                || p.session_id.as_deref() == Some(session)
        });
        let p = candidates.next()?;
        if candidates.next().is_some()
            || p.pid != pid
            || p.agent != "agy"
            || json!(p.pane) != record["pane"]
            || json!(p.cwd) != record["cwd"]
            || p.pending_questions != 0
            || p.session_id.as_deref().is_some_and(|s| s != session)
        {
            return None;
        }
        p.started
    }

    fn check(&self, files: &Path, record: &Value, first: bool) -> Result<()> {
        check_child(files, self.pid)?;
        if serde_json::from_slice::<Value>(&fs::read(files.join("worker.json"))?)? != *record {
            return Err("Lost agy launch".into());
        }
        let path = files.join("acp-identity");
        let expected = serde_json::to_vec(&(
            self.pid,
            self.started,
            &self.session,
            &record["pane"],
            &record["cwd"],
            &record["task"],
            &record["request"],
        ))?;
        if first && !path.try_exists()? && !files.join("acp-generation").try_exists()? {
            fs::File::create_new(&path)?.write_all(&expected)?;
        }
        if fs::read(path)? != expected {
            return Err("Changed agy launch".into());
        }
        Ok(())
    }

    pub fn confirm(&mut self, token: &str, files: &Path, record: &Value, base: &str) -> Result<()> {
        let panes = overlord::sessions(base)?;
        let (_, _, child) = window::markers(token, files)?;
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        let next = Self::read(files, record, &panes, child.as_deref()).ok_or("Lost agy launch")?;
        if (next.pid, next.started, &next.session) != (self.pid, self.started, &self.session) {
            return Err("Changed agy launch".into());
        }
        crate::slots::with_claim(token, |_| next.check(files, record, true))??;
        *self = next;
        Ok(())
    }

    fn pending(&self, seen: &Value, binding: (u64, u64)) -> bool {
        seen["generation"] == binding.0
            && seen["route_generation"] == binding.1
            && seen["provider_session"] == self.session
            && seen["routed"] == true
            && seen["retiring"] != true
            && seen["phase"] == "ready"
            && seen["taken"] == false
            && seen["reported"] == false
    }

    fn verify(
        &self,
        endpoint: &str,
        key: &Path,
        record: &Value,
        base: &str,
        binding: (u64, u64),
    ) -> Result<()> {
        let fresh = super::machines::peer::transport::facts(endpoint, key, &record["task"], false)?;
        if !self.pending(&fresh, binding) {
            return Err("Worker authority changed before ACP retry".into());
        }
        let panes = overlord::sessions(base)?;
        if Self::start(record, &panes, self.pid, &self.session) != Some(self.started) {
            return Err("Lost agy launch".into());
        }
        Ok(())
    }

    pub fn retry(
        mut self,
        endpoint: &str,
        key: &Path,
        (token, files, record, base): (&str, &Path, &Value, &str),
    ) -> Result<()> {
        let binding = read_generation(files).ok_or("Missing ACP generation")?;
        self.verify(endpoint, key, record, base, binding)?;
        self.stream.set_nonblocking(true)?;
        crate::slots::with_claim(token, |_| -> Result<()> {
            self.check(files, record, false)?;
            if read_generation(files) != Some(binding) {
                return Err("ACP launch generation changed".into());
            }
            let ready = files.join("acp-ready");
            fs::write(
                &ready,
                serde_json::to_vec(&(self.pid, self.started, &self.session, binding))?,
            )?;
            if let Err(error) = self.stream.write_all(&[1]) {
                fs::remove_file(ready)?;
                return Err(error.into());
            }
            Ok(())
        })?
    }
}

pub(super) fn bind_generation(token: &str, files: &Path, binding: (u64, u64)) -> Result<()> {
    use std::io::Write as _;
    let path = files.join("acp-generation");
    crate::slots::with_claim(token, |_| -> Result<()> {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => file.write_all(format!("{}:{}", binding.0, binding.1).as_bytes())?,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if read_generation(files) != Some(binding) {
                    return Err("ACP launch generation changed".into());
                }
            }
            Err(e) => return Err(e.into()),
        }
        Ok(())
    })??;
    Ok(())
}

pub(super) fn bind_thread(token: &str, files: &Path, thread: &Value, name: &str) -> Result<()> {
    let generation = thread["basis"]["task"]["expected"]["generation"]
        .as_u64()
        .ok_or("Missing ACP assignment generation")?;
    let route = thread["generation"]
        .as_u64()
        .ok_or("Missing ACP route generation")?
        + u64::from(thread["session"] != json!(name));
    bind_generation(token, files, (generation, route))
}

pub(super) fn read_generation(files: &Path) -> Option<(u64, u64)> {
    let text = std::fs::read_to_string(files.join("acp-generation")).ok()?;
    let (task, route) = text.split_once(':')?;
    Some((task.parse().ok()?, route.parse().ok()?))
}

pub(super) fn retry_peer(
    standing: super::generated::Standing,
    launch: Option<&Registration>,
    seen: &Value,
    generation: Option<(u64, u64)>,
) -> bool {
    standing == super::generated::Standing::Working
        && generation.is_some_and(|g| launch.is_some_and(|r| r.pending(seen, g)))
}

pub(super) fn observe<'a>(
    files: &Path,
    record: &Value,
    panes: &[overlord::Pane],
    pane: Option<&'a overlord::Pane>,
    child: Option<&str>,
) -> (
    Option<&'a overlord::Pane>,
    Option<String>,
    Option<Registration>,
) {
    if record["agent"] == "agy" {
        let launch = child.and_then(|pid| Registration::read(files, record, panes, Some(pid)));
        (None, launch.as_ref().map(|r| r.session.clone()), launch)
    } else {
        let agent = pane.filter(|p| p.agent != "shell" && !p.state_approx);
        (agent, agent.and_then(|p| p.session_id.clone()), None)
    }
}

pub(super) fn wait(record: &Value, act: Act, exited: bool, panes: &[overlord::Pane]) -> bool {
    record["agent"] == "agy"
        && (matches!(act, Act::Close | Act::Exit)
            || (act == Act::Release
                && (!exited
                    || panes.iter().any(|p| {
                        json!(p.pane) == record["pane"] || json!(p.cwd) == record["cwd"]
                    }))))
}

pub(super) fn unentered(files: &Path) -> bool {
    std::fs::read_to_string(files.join("exit")).as_deref().ok() == Some("network hold")
        && files
            .join("entered")
            .try_exists()
            .is_ok_and(|exists| !exists)
        && files.join("agent").try_exists().is_ok_and(|exists| !exists)
}

pub(super) fn blank_shell(base: &str, record: &Value, panes: &[overlord::Pane]) -> bool {
    let mut candidates = panes
        .iter()
        .filter(|p| json!(p.pane) == record["pane"] || json!(p.pid) == record["pid"]);
    let Some(p) = candidates.next() else {
        return false;
    };
    candidates.next().is_none()
        && p.agent == "shell"
        && !p.state_approx
        && p.pending_questions == 0
        && p.session_id.as_deref().unwrap_or_default().is_empty()
        && json!(p.pane) == record["pane"]
        && json!(p.pid) == record["pid"]
        && p.started.is_some()
        && json!(p.started) == record["started"]
        && json!(p.cwd) == record["cwd"]
        && overlord::screen(base, &p.pane).is_ok_and(|s| s.trim().is_empty())
}
