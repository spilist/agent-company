//! A bridge over stdio or HTTP. The operator chooses the thread and session outside the protocol.
use super::{Result, client};
#[path = "mcp_http.rs"]
pub(super) mod http;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
};

struct Bridge<'a> {
    endpoint: &'a str,
    credential: &'a Path,
    thread: &'a str,
    /// Offer and run only the tools that write nothing.
    read: bool,
    /// Add the first-screen board to `status`.
    board: bool,
    conversation: Option<&'a str>,
    incompatible: bool,
}

mod tools;
use tools::{RELAY, TOOLS, Tool};
const LABEL: &str = "Unverified user quote relayed by a session";

fn statement_id(args: &Value) -> Value {
    json!([args["conversation"], args["event"], args["revision"]])
}

fn request_key(thread: &str, tool: &str, identity: Value) -> Result<String> {
    let digest = crate::storage::digest(&serde_json::to_vec(&json!([thread, tool, identity]))?);
    Ok(format!("mcp-{digest}"))
}

pub(super) const GOAL_LABEL: &str = "Session goal proposal";

pub(super) fn goal_proposal(thread: &str, key: &str, body: &str) -> Option<Value> {
    let (label, raw) = body.split_once('\n')?;
    if label != GOAL_LABEL || !key.starts_with("mcp-") {
        return None;
    }
    let tool = TOOLS.iter().find(|tool| tool.name == "propose_goal")?;
    let args: Value = serde_json::from_str(raw).ok()?;
    (tool.valid(&args) && request_key(thread, tool.name, args["key"].clone()).ok()? == key)
        .then(|| json!({"title":args["title"],"intent":args["intent"]}))
}

fn metadata(header: &str) -> Option<Value> {
    let (label, json) = header.split_once('\n')?;
    if label != LABEL {
        return None;
    }
    serde_json::from_str(json).ok()
}

pub(super) fn relay(thread: &str, key: &str, body: &str) -> Option<Value> {
    let (header, text) = body.split_once("\n\n")?;
    let mut args = metadata(header)?;
    args.as_object_mut()?.insert("text".into(), json!(text));
    (RELAY.valid(&args)
        && args["role"] == "user"
        && request_key(thread, RELAY.name, statement_id(&args)).ok()? == key)
        .then_some(args)
}

fn same_event(a: &Value, b: &Value) -> bool {
    a["conversation"] == b["conversation"] && a["event"] == b["event"]
}

pub(super) fn check_first(
    db: &rusqlite::Connection,
    thread: &str,
    key: &str,
    body: &str,
) -> Result<()> {
    let Some(incoming) = relay(thread, key, body) else {
        return Ok(());
    };
    if incoming.get("previous_revision").is_some() {
        return Err("An edit must amend its original relay".into());
    }
    let mut statement = db.prepare(
        "SELECT substr(body,1,instr(body,char(10)||char(10))-1) FROM workspace_comments
         WHERE id GLOB 'mcp-*' AND json_extract(source,'$.record.relay')=1",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let prior = metadata(row.get_ref(0)?.as_str()?).ok_or("Unreadable relay identity")?;
        if same_event(&prior, &incoming) {
            return Err("Another revision needs the current previous_revision".into());
        }
    }
    Ok(())
}

pub(super) fn check_edit(
    db: &rusqlite::Connection,
    thread: &str,
    comment: &str,
    key: &str,
    body: &str,
) -> Result<bool> {
    use rusqlite::OptionalExtension;
    let original: Option<String> = db.query_row(
        "SELECT body FROM workspace_comments WHERE id=?1 AND thread=?2 AND json_extract(source,'$.record.relay')=1",
        [comment,thread], |row| row.get(0),
    ).optional()?;
    let Some(original) = original else {
        return Ok(false);
    };
    let prior = match super::amendments::latest(db, comment)? {
        Some(edit) => relay(thread, &edit.id, &edit.body),
        None => relay(thread, comment, &original),
    }
    .ok_or("Unreadable current revision")?;
    let next = relay(thread, key, body).ok_or("A relay edit needs a valid source and revision")?;
    if !same_event(&prior, &next) || next["previous_revision"] != prior["revision"] {
        return Err("This edit does not follow the current revision of this relay".into());
    }
    Ok(true)
}

pub(super) fn tool_names(read: bool) -> Vec<&'static str> {
    TOOLS
        .iter()
        .filter(|tool| !read || tool.reads())
        .map(|tool| tool.name)
        .collect()
}

fn valid_status(status: &Value, thread: &str) -> bool {
    status["thread"]["id"] == thread
        && ["frames", "interpretations"].iter().all(|key| {
            status[*key]
                .as_array()
                .is_some_and(|rows| rows.iter().all(|row| row["thread"] == thread))
        })
        && status["board"]
            .as_array()
            .is_some_and(|lines| !lines.is_empty() && lines.iter().all(Value::is_string))
}

impl Bridge<'_> {
    fn state(&self) -> Result<Value> {
        let whole = || client::session_call(self.endpoint, self.credential, "state", None);
        if crate::journal::store::validate_key(self.thread).is_err() {
            return whole();
        }
        let route = format!("state?task={}", self.thread);
        match client::session_call(self.endpoint, self.credential, &route, None) {
            Err(error) if error.to_string().contains("No task") => whole(),
            other => other,
        }
    }
    fn tools(&self) -> impl Iterator<Item = &'static Tool> {
        TOOLS
            .iter()
            .filter(|tool| !self.read || tool.reads())
            .map(|tool| {
                if self.conversation.is_some() && tool.name == RELAY.name {
                    &RELAY
                } else {
                    tool
                }
            })
    }
    fn call(&self, params: &Value) -> Result<Value> {
        let tool = self
            .tools()
            .find(|tool| params["name"] == tool.name)
            .ok_or("Unknown tool")?;
        let empty = json!({});
        let args = params.get("arguments").unwrap_or(&empty);
        let dedicated = self.conversation.filter(|_| tool.name == RELAY.name);
        if !tool.valid(args)
            || dedicated.is_some_and(|id| args["conversation"] != id || args["role"] != "user")
        {
            return Err("Expected exactly the declared nonblank string arguments".into());
        }
        if self.board && tool.name == "status" && self.incompatible {
            return Err("Compact status unavailable; upgrade the workspace controller".into());
        }
        if self.board && tool.name == "status" {
            crate::journal::store::validate_key(self.thread)?;
            let route = format!("state?status={}", self.thread);
            let mut response = client::session_call(self.endpoint, self.credential, &route, None)?;
            let status = response["status"].take();
            if !valid_status(&status, self.thread) {
                if status.get("thread").is_some_and(Value::is_null) {
                    return Err("Connected thread unavailable".into());
                }
                return Err("Compact status unavailable; upgrade the workspace controller".into());
            }
            let mut status = status;
            status["statements"] = json!({
                "reply_requests": !self.read && self.conversation.is_some(),
                "coverage": "Unconfirmed for unsent messages, missing original IDs or failed calls. Source and identity are unverified."
            });
            if self.conversation.is_some() {
                status["statements"]["edits"] = json!(
                    "Revisions are opaque. A correction needs previous_revision from the source. Unknown order is unconfirmed."
                );
            }
            return Ok(status);
        }
        let state = self.state()?;
        let thread = state["threads"]
            .as_array()
            .and_then(|rows| rows.iter().find(|t| t["id"] == self.thread))
            .ok_or("Connected thread unavailable")?;
        let related = |key: &str| {
            state[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["thread"] == self.thread)
        };
        let (identity, label) = match tool.name {
            "status" => {
                return Ok(
                    json!({"thread":thread,"frames":related("frames").collect::<Vec<_>>(),"interpretations":related("interpretations").collect::<Vec<_>>() }),
                );
            }
            "evidence" => {
                let Some(id) = self.conversation else {
                    return Ok(json!(related("comments").collect::<Vec<_>>()));
                };
                let mut records = Vec::new();
                for c in related("comments")
                    .filter(|c| c["relay"]["conversation"] == id && c["actor"] == state["actor"])
                {
                    let digest = c["amended"]
                        .get("digest")
                        .unwrap_or(&c["source"]["snapshot"]);
                    let mut record = c.clone();
                    record["outcomes"] = Value::Array(
                        related("message_outcomes")
                            .filter(|o| o["source"] == c["id"] && o["digest"] == *digest)
                            .map(|o| {
                                let mut outcome = o.clone();
                                if o["kind"] == "answered" {
                                    outcome["reply"] = json!(
                                        related("comments").find(|r| r["id"] == o["reference"])
                                    );
                                }
                                outcome
                            })
                            .collect(),
                    );
                    records.push(record);
                }
                return Ok(Value::Array(records));
            }
            "decisions" => {
                return Ok(json!(
                    related("questions")
                        .map(|q| {
                            let answer = related("comments").find(|c| c["id"] == q["answer"]);
                            json!({"question":q,"answer":answer})
                        })
                        .collect::<Vec<_>>()
                ));
            }
            "record_statement" => (statement_id(args), LABEL),
            "propose_goal" => (args["key"].clone(), GOAL_LABEL),
            "suggest_answer" => {
                if !related("questions").any(|q| q["id"] == args["question"]) {
                    return Err("Unknown question in connected thread".into());
                }
                (args["key"].clone(), "Session answer suggestion")
            }
            "ask" => {
                return self.ask(args);
            }
            _ => return Err("Unknown tool".into()),
        };
        let key = request_key(self.thread, tool.name, identity)?;
        let mut command = json!({"operation":"comment", "thread":self.thread});
        if dedicated.is_some() {
            let mut metadata = json!({"conversation":args["conversation"], "event":args["event"],
                "revision":args["revision"], "role":args["role"]});
            let mut originals = related("comments").filter(|row| same_event(&row["relay"], args));
            let existing = originals.next();
            if originals.next().is_some() {
                return Err("Ambiguous relay identity".into());
            }
            if let Some(previous) = args.get("previous_revision") {
                let original = existing
                    .filter(|c| c["actor"] == state["actor"])
                    .ok_or("Unknown relay")?;
                metadata["previous_revision"] = previous.clone();
                command["operation"] = json!("amend");
                command["comment"] = original["id"].clone();
            } else {
                command["request_reply"] = json!(true);
            }
            let text = args["text"].as_str().ok_or("Missing user text")?;
            command["body"] = json!(format!("{label}\n{metadata}\n\n{text}"));
        } else {
            command["body"] = json!(format!("{label}\n{args}"));
        }
        let request = json!({"key":key,"command":command});
        client::session_call(self.endpoint, self.credential, "commands", Some(&request))
    }
    fn ask(&self, args: &Value) -> Result<Value> {
        let key = args["key"].as_str().unwrap_or_default();
        crate::journal::store::validate_key(key)?;
        let list = |field: &str| -> Vec<String> {
            args[field]
                .as_str()
                .into_iter()
                .flat_map(str::lines)
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let context = client::call(
            self.endpoint,
            self.credential,
            &format!("question-context?thread={}", self.thread),
            None,
        )?;
        let alongside = args["alongside"].is_string();
        let supersede = match args["supersedes"].as_str() {
            Some(target) => Some(target.to_owned()),
            None if alongside => None,
            None => match context["state"].as_str() {
                Some("stale" | "mending") => context["id"].as_str().map(str::to_owned),
                _ => None,
            },
        };
        let mut command = json!({
            "operation": "question", "thread": self.thread, "basis": context["basis"],
            "body": args["body"], "options": list("options"), "respondent": "commander",
            "affects": [], "supersedes": supersede
        });
        let steps = list("steps");
        if !steps.is_empty() {
            command["steps"] = json!(steps);
        }
        if let Some(grounds) = args["grounds"].as_str() {
            command["grounds"] = json!(grounds);
        }
        if let Some(secret) = args["secret"].as_str() {
            let parts: Vec<&str> = secret.split('/').collect();
            if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
                return Err("secret must be SLUG/DESTINATION/NAME".into());
            }
            command["secret"] = json!({"slug":parts[0],"destination":parts[1],"name":parts[2]});
        }
        if supersede.is_none() {
            command["alongside"] = json!(true);
        }
        let request = json!({"key":key,"command":command});
        client::session_call(self.endpoint, self.credential, "commands", Some(&request))
    }
}

/// The one protocol version this bridge negotiates and, over HTTP, accepts in a header.
const VERSION: &str = "2025-11-25";

#[derive(Default)]
enum Phase {
    #[default]
    New,
    Initializing,
    Ready,
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

impl Phase {
    fn respond(&mut self, bridge: &Bridge<'_>, msg: Value) -> Option<Value> {
        let id = &msg["id"];
        let Some(method) = msg["method"].as_str().filter(|_| msg["jsonrpc"] == "2.0") else {
            return Some(error(&Value::Null, -32600, "Invalid request"));
        };
        if msg.get("id").is_none() {
            if method == "notifications/initialized" && matches!(self, Self::Initializing) {
                *self = Self::Ready;
            }
            return None;
        }
        if !(id.is_string() || id.is_i64() || id.is_u64()) {
            return Some(error(&Value::Null, -32600, "Invalid request ID"));
        }
        let result = match method {
            "ping" => json!({}),
            "initialize" if matches!(self, Self::New) => {
                let params = &msg["params"];
                if !params["protocolVersion"].is_string()
                    || !params["capabilities"].is_object()
                    || !params["clientInfo"]["name"].is_string()
                    || !params["clientInfo"]["version"].is_string()
                {
                    return Some(error(id, -32602, "Invalid initialization parameters"));
                }
                *self = Self::Initializing;
                json!({"protocolVersion":VERSION,"capabilities":{"tools":{}},"serverInfo":{"name":"ac","version":env!("CARGO_PKG_VERSION")}})
            }
            _ if !matches!(self, Self::Ready) => {
                return Some(error(id, -32002, "Initialize first"));
            }
            "tools/list" => {
                json!({"tools":bridge.tools().map(|tool| tool.schema(bridge.board)).collect::<Vec<_>>()})
            }
            "tools/call" => {
                let (failed, text) = match bridge.call(&msg["params"]) {
                    Ok(value) => (false, value.to_string()),
                    Err(_) if bridge.conversation.is_some() && msg["params"]["name"] == RELAY.name =>
                        (true, "Unconfirmed statement. Check the conversation, actor, role=user, event, revision and exact text. A distinct edit needs previous_revision matching the current source version. If order is unknown, check evidence. Retry only identical input.".into()),
                    Err(e) => (true, e.to_string()),
                };
                json!({"isError":failed,"content":[{"type":"text","text":text}]})
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

pub(super) fn run(endpoint: &str, credential: &Path, thread: &str) -> Result<()> {
    let bridge = Bridge {
        endpoint,
        credential,
        thread,
        read: false,
        board: false,
        conversation: None,
        incompatible: false,
    };
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut phase = Phase::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        if input
            .by_ref()
            .take(1024 * 1024)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        if !line.ends_with(b"\n") {
            return Err("Expected a newline-terminated MCP message up to 1 MiB".into());
        }
        let response = match serde_json::from_slice(&line) {
            Ok(msg) => phase.respond(&bridge, msg),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}
