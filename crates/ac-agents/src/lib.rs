pub mod account;
mod claude;
mod codex;
pub mod limit;
use codex::codex_state;
mod trust;
pub mod usage;
pub mod worker;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub timestamp: String,
    pub kind: String,
    pub role: String,
    pub origin: String,
    pub content: Vec<Value>,
    pub record: Value,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks {
    pub person: bool,
    pub automated: bool,
    pub meta: bool,
    pub summary: bool,
    pub sidechain: bool,
    pub headless: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiptRow {
    Delivered {
        id: Option<String>,
        text: String,
        delivered_at: Option<String>,
        marks: Marks,
        origin_kind: Option<String>,
    },
    Withdrawn {
        text: String,
        queued_at: Option<String>,
    },
}

pub struct Decoded {
    pub session: Option<String>,
    pub event: Option<Event>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    Prompt,
    Start,
    Resume,
    Clear,
    Compact,
    Other,
    Boundary,
    PreTool,
    Stop,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Hook {
    pub moment: Moment,
    pub session: String,
    pub turn: String,
    pub prompt: Option<String>,
    pub transcript: Option<String>,
    pub subagent: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Turn {
    pub origin: &'static str,
    pub text: String,
}

pub type Vars = HashMap<OsString, OsString>;

#[derive(Default)]
pub struct Located {
    pub path: Option<PathBuf>,
    pub checkout: Option<String>,
    pub kind: Option<&'static str>,
}

/// How to start an agent CLI for one prompt in a slot: where to run it, its arguments, and the
/// names of the environment variables it needs beyond a terminal program's.
pub struct Start {
    pub cwd: PathBuf,
    pub argv: Vec<OsString>,
    pub env: &'static [&'static str],
}

fn told(prompt: &Path) -> OsString {
    format!("Read the file {} and do what it says.", prompt.display()).into()
}

pub trait Agent: Sync {
    fn hook_settings(&self) -> &'static str;
    fn hook_project(&self) -> Option<PathBuf> {
        None
    }

    /// Folder roots whose trust may be consulted at startup or when entering the checkout.
    fn trust_paths(&self, tree: &Path) -> Vec<PathBuf> {
        let cwd = self.interactive(tree, Path::new("prompt.txt")).cwd;
        let mut paths = vec![tree.to_path_buf()];
        if cwd != tree {
            paths.push(cwd);
        }
        paths
    }

    fn trust_config(&self, home: &Path) -> Result<PathBuf>;
    fn trust_present(&self, home: &Path, slot: &Path) -> Result<bool>;
    fn trust_add(&self, home: &Path, slot: &Path) -> Result<()>;
    fn trust_remove(&self, home: &Path, slot: &Path) -> Result<bool>;
    fn interactive(&self, tree: &Path, prompt: &Path) -> Start;
    fn exit(&self) -> &'static str;
    /// Recognize a folder trust dialog from the visible terminal, not generic questions.
    fn trust_prompt(&self, _screen: &str) -> bool {
        false
    }
    fn decode(&self, record: &Value) -> Result<Decoded>;
    fn owns(&self, row: &Value) -> bool;
    fn marks(&self, row: &Value) -> Marks;
    /// Whether a row ends its turn, after which [`Agent::replies`] may have something new.
    fn closes(&self, _row: &Value) -> bool {
        false
    }
    /// The closing text that answered each asked prompt in the first `length` bytes of a log.
    /// A prompt whose reply the log cannot tie to it has none.
    fn replies(
        &self,
        _log: &std::fs::File,
        _length: u64,
        _asked: &[&str],
    ) -> std::io::Result<std::collections::HashMap<String, String>> {
        Ok(Default::default())
    }
    fn locate(&self, vars: &Vars, session: &str, transcript: Option<&str>) -> Located;
    fn turns(&self, records: &[Value]) -> (Vec<Turn>, Option<&'static str>);
    fn unarchived_receipt_rows(&self, _log: &[u8]) -> Vec<ReceiptRow> {
        Vec::new()
    }
    fn command_surface(&self, _text: &str) -> Option<String> {
        None
    }
    /// The characters of context a hook may add inside a running turn; `None` means the agent
    /// has no mid-turn channel.
    fn limit(&self) -> Option<u64> {
        None
    }
    /// Can a PreToolUse hook supply context without deciding whether the tool runs?
    fn pre_tool_context(&self) -> bool {
        false
    }
    /// Keep diagnostics visible to the operator and let the agent investigate through supported
    /// tool context and one Stop continuation.
    fn hook_warning(&self, hook: &Hook, event: &Value, reason: &str) -> String {
        let action = format!(
            "AC hook: {reason} Check workspace delivery and owed replies. Report any gap and leave repair commands to the operator. Do not replay an uncertain send."
        );
        match hook.moment {
            Moment::Stop if !hook.subagent && event["stop_hook_active"] == false => {
                format!(
                    "{}\n",
                    json!({"systemMessage":reason,"decision":"block","reason":action})
                )
            }
            Moment::Boundary | Moment::PreTool
                if !hook.subagent
                    && (hook.moment == Moment::Boundary || self.pre_tool_context()) =>
            {
                self.render(hook.moment, Some(reason), Some(&action))
            }
            _ => self.render(hook.moment, Some(reason), None),
        }
    }

    /// The hook output for this agent's CLI: a message shown to the person and context for the
    /// model, never a decision.
    fn render(&self, moment: Moment, message: Option<&str>, context: Option<&str>) -> String {
        let name = match moment {
            Moment::Prompt => "UserPromptSubmit",
            Moment::Boundary => "PostToolBatch",
            Moment::PreTool => "PreToolUse",
            Moment::Stop => "Stop",
            _ => "SessionStart",
        };
        let context = context.map(|text| json!({"hookEventName":name,"additionalContext":text}));
        let mut output = json!({"systemMessage":message,"hookSpecificOutput":context});
        if let Some(fields) = output.as_object_mut() {
            fields.retain(|_, value| !value.is_null());
        }
        format!("{output}\n")
    }
}

type Named = (&'static str, &'static dyn Agent);

static AGENTS: [Named; 2] = [("claude", &claude::Claude), ("codex", &codex::Codex)];

pub fn ids() -> impl Iterator<Item = &'static str> {
    AGENTS.iter().map(|(id, _)| *id)
}

pub fn agent(name: &str) -> Option<&'static dyn Agent> {
    AGENTS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, agent)| *agent)
}

fn owner(recorded: Option<&str>, event: &Event) -> Option<&'static Named> {
    let owns = |(id, agent): &&Named| {
        recorded.is_none_or(|name| *id == name) && agent.owns(&event.record["payload"])
    };
    AGENTS.iter().find(owns)
}

pub fn marks(recorded: Option<&str>, event: &Event) -> Marks {
    owner(recorded, event).map_or_else(Marks::default, |(_, agent)| {
        agent.marks(&event.record["payload"])
    })
}

pub fn closes(recorded: Option<&str>, event: &Event) -> bool {
    owner(recorded, event).is_some_and(|(_, agent)| agent.closes(&event.record["payload"]))
}

/// Whether journal admission may cite the event as a person's source. Codex events keep the
/// role-only rule until their origin migration; a Claude Code event needs a recorded human origin;
/// an event no adapter owns is never a source.
pub fn citable(recorded: Option<&str>, event: &Event) -> bool {
    let owner = owner(recorded, event).filter(|_| event.role == "user");
    owner.is_some_and(|(id, _)| event.origin == "user" || *id == "codex")
}

pub fn hook(event: &Value) -> Result<Option<Hook>> {
    let moment = match (event["hook_event_name"].as_str(), event["source"].as_str()) {
        (Some("UserPromptSubmit"), _) => Moment::Prompt,
        (Some("SessionStart"), Some("startup")) => Moment::Start,
        (Some("SessionStart"), Some("resume")) => Moment::Resume,
        (Some("SessionStart"), Some("clear")) => Moment::Clear,
        (Some("SessionStart"), Some("compact")) => Moment::Compact,
        (Some("SessionStart"), _) => Moment::Other,
        (Some("PostToolBatch"), _) => Moment::Boundary,
        (Some("PreToolUse"), _) => Moment::PreTool,
        (Some("Stop"), _) => Moment::Stop,
        _ => return Ok(None),
    };
    let text = |key: &str| event[key].as_str().filter(|text| !text.is_empty());
    let session = match (moment, text("session_id")) {
        (_, Some(session)) => session,
        (Moment::Other, None) => "",
        _ => return Err("missing session_id".into()),
    };
    let prompt = text("prompt").filter(|_| moment == Moment::Prompt);
    Ok(Some(Hook {
        moment,
        session: session.into(),
        turn: event["turn_id"].as_str().unwrap_or_default().into(),
        prompt: prompt.map(str::to_owned),
        transcript: text("transcript_path").map(str::to_owned),
        subagent: text("agent_id").is_some(),
    }))
}

fn text(content: &[Value], kind: &str) -> String {
    let parts = content.iter().filter(|part| part["type"] == kind);
    let parts: Vec<&str> = parts.filter_map(|part| part["text"].as_str()).collect();
    parts.join("\n")
}

fn required<'a>(object: &'a Value, name: &str) -> Result<&'a str> {
    object[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("missing or empty {name}").into())
}

#[cfg(test)]
mod tests;
