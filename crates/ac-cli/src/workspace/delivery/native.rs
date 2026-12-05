use super::types::Availability;
use crate::workspace::Result;
use serde_json::{Value, json};
use std::{
    os::unix::net::UnixStream,
    path::Path,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, protocol::WebSocketConfig};

const TIMEOUT: Duration = Duration::from_secs(5);

pub struct Native {
    socket: WebSocket<UnixStream>,
    sequence: u64,
}

pub fn endpoint_path(endpoint: &str) -> Result<&Path> {
    let path = endpoint
        .strip_prefix("unix://")
        .ok_or("Codex delivery requires an explicit unix:///absolute/path endpoint")?;
    if !Path::new(path).is_absolute() || path.contains(['?', '#', '\0']) {
        return Err(
            "Codex endpoint must name an absolute local Unix socket path without query or fragment"
                .into(),
        );
    }
    Ok(Path::new(path))
}

impl Native {
    pub fn connect(endpoint: &str) -> Result<Self> {
        let stream = UnixStream::connect(endpoint_path(endpoint)?)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(2 * 1024 * 1024))
            .max_frame_size(Some(2 * 1024 * 1024));
        let (socket, _) =
            tungstenite::client::client_with_config("ws://localhost/", stream, Some(config))?;
        let mut client = Self {
            socket,
            sequence: 0,
        };
        client.call("initialize",json!({"clientInfo":{"name":"agent_company_delivery","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}}))?;
        client.socket.send(Message::Text(
            json!({"method":"initialized"}).to_string().into(),
        ))?;
        Ok(client)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.sequence += 1;
        let id = self.sequence;
        self.socket.send(Message::Text(
            json!({"id":id,"method":method,"params":params})
                .to_string()
                .into(),
        ))?;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or("Codex response timed out")?;
            self.socket.get_mut().set_read_timeout(Some(remaining))?;
            let message = self.socket.read()?;
            let Message::Text(text) = message else {
                continue;
            };
            let value: Value = serde_json::from_str(&text)?;
            if value.get("id") != Some(&json!(id)) || value.get("method").is_some() {
                continue;
            }
            if let Some(error) = value.get("error") {
                return Err(format!(
                    "Codex {method} rejected the request: {}",
                    error["message"]
                        .as_str()
                        .unwrap_or("unknown provider error")
                )
                .into());
            }
            return value
                .get("result")
                .cloned()
                .ok_or_else(|| "Codex response has no result".into());
        }
    }

    pub fn observe(&mut self, provider: &str) -> Result<(Availability, String)> {
        let value = self.call(
            "thread/read",
            json!({"threadId":provider,"includeTurns":false}),
        )?;
        if value["thread"]["id"] != provider {
            return Err("Codex returned a different provider session identity".into());
        }
        let status = &value["thread"]["status"];
        let availability = match status["type"].as_str() {
            Some("idle") => Availability::Idle,
            Some("active")
                if status["activeFlags"].as_array().is_some_and(|flags| {
                    flags
                        .iter()
                        .any(|f| f == "waitingOnApproval" || f == "waitingOnUserInput")
                }) =>
            {
                Availability::Question
            }
            Some("active") => Availability::Busy,
            _ => Availability::Unavailable,
        };
        if matches!(availability, Availability::Idle | Availability::Busy) {
            let account = self.call("account/read", json!({"refreshToken":false}))?;
            if account["requiresOpenaiAuth"] == true && account["account"].is_null() {
                return Ok((
                    Availability::Unavailable,
                    "The native provider reports that login is required".into(),
                ));
            }
        }
        let detail = match availability {
            Availability::Idle => "The matching provider session is loaded and idle",
            Availability::Busy => {
                "The matching provider session is active; the native queue owns turn ordering"
            }
            Availability::Question => {
                "The provider is waiting for an approval or answer; input remains pending"
            }
            Availability::Unavailable => {
                "The provider session is not loaded or reports an error; no session was resumed"
            }
        };
        Ok((availability, detail.into()))
    }

    pub fn submit(&mut self, provider: &str, id: &str, text: &str) -> Result<String> {
        let value = self.call("thread/queue/add",json!({"threadId":provider,"clientUserMessageId":id,"input":[{"type":"text","text":text,"text_elements":[]}]}))?;
        let queued = &value["queuedSubmission"];
        if queued["clientUserMessageId"] != id || queued["input"][0]["text"] != text {
            return Err("Codex queue response did not identify the exact notification; submission outcome is uncertain".into());
        }
        let submission = queued["id"]
            .as_str()
            .filter(|id| !id.trim().is_empty())
            .ok_or("Codex queue response omitted its submission identity")?;
        Ok(submission.into())
    }
}
