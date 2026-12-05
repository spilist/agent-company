mod codex;
mod generated;
mod lineage;
mod reader;
mod store;
mod view;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub use reader::{history, read};
pub use store::{import_codex, select_codex};
pub use view::markdown;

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

#[derive(Debug, Serialize)]
pub struct Source {
    pub snapshot: String,
    pub line: i64,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub event: Event,
    pub sources: Vec<Source>,
    pub selected: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct Conversation {
    pub session: String,
    pub head: Option<String>,
    pub view: &'static str,
    pub total_events: usize,
    pub first_event: usize,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Serialize)]
pub struct Receipt {
    pub session: String,
    pub snapshot: String,
    pub source_bytes: usize,
    pub consumed_bytes: usize,
    pub deferred_bytes: usize,
    pub selected_events: usize,
    pub inserted: usize,
    pub replayed: usize,
}

#[derive(Debug, Serialize)]
pub struct SelectionReceipt {
    pub session: String,
    pub head: String,
    pub imports: Vec<Receipt>,
}

pub const USAGE: &str = "usage: ac conversations import-codex STORE LOG...\n       ac conversations select-codex STORE EXPECTED_HEAD_OR_none HEAD_LOG ANCESTOR_LOG...\n       ac conversations show STORE SESSION [EVENT_ID]\n       ac conversations history STORE SESSION [EVENT_ID]\n       ac conversations export STORE SESSION [--history]";

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help"] | ["-h"] => println!("{USAGE}"),
        ["import-codex", root, paths @ ..] if !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            let receipts = import_codex(Path::new(root), &paths)?;
            deliver_receipt(&receipts)?;
        }
        ["select-codex", root, expected, paths @ ..] if !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            let expected = (*expected != "none").then_some(*expected);
            deliver_receipt(&select_codex(Path::new(root), expected, &paths)?)?;
        }
        [action @ ("show" | "history"), root, session, tail @ ..] if tail.len() <= 1 => {
            let around = tail.first().copied();
            let conversation = if *action == "history" {
                history(Path::new(root), session, around)?
            } else {
                read(Path::new(root), session, around)?
            };
            println!("{}", serde_json::to_string_pretty(&conversation)?);
        }
        ["export", root, session] => {
            print!("{}", markdown(&read(Path::new(root), session, None)?));
        }
        ["export", root, session, "--history"] => {
            print!("{}", markdown(&history(Path::new(root), session, None)?));
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn deliver_receipt(receipt: &impl Serialize) -> Result<()> {
    let output = serde_json::to_string_pretty(receipt)?;
    writeln!(std::io::stdout().lock(), "{output}")
        .map_err(|error| format!("import committed, but its receipt could not be delivered ({error}); retry the same inputs to recover the receipt"))?;
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod lineage_tests;
