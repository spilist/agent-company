use super::{SubagentExpected, SubagentResult};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf};

/// Unix-millisecond spans `[start, end)` in which a session held a role; `None` is still open.
pub type Spans = Vec<(u64, Option<u64>)>;

/// Direct authority stays separate from the root of the provider's spawn chain.
#[derive(Default)]
pub struct Session {
    pub main: Spans,
    pub work: Spans,
    pub child: bool,
    pub starter: Option<String>,
    pub path: Option<PathBuf>,
}
pub type Sessions = BTreeMap<(String, String), Session>;

pub type Counts = [Option<u64>; 4];

pub enum Record {
    Provider(String),
    Model(String),
    Cumulative(Counts),
    Message {
        key: String,
        model: String,
        provider: String,
        counts: Counts,
        gap: bool,
        opens: Vec<(String, Option<SubagentExpected>)>,
    },
    Messages {
        call: Option<String>,
        rows: Vec<(String, String, String, Counts, Option<u64>)>,
        gap: bool,
        result: Option<SubagentResult>,
    },
    SubagentStarted(String, Option<SubagentExpected>),
    Gap,
    Skip,
}

pub(super) fn label(v: &Value) -> String {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 100
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-/:".contains(&b))
        })
        .unwrap_or("unknown")
        .to_owned()
}
