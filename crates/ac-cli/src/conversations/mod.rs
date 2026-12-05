mod codex;
mod generated;
mod store;
mod view;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub use store::{import_codex, read};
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
}

#[derive(Debug, Serialize)]
pub struct Conversation {
    pub session: String,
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

pub const USAGE: &str = "usage: ac conversations import-codex STORE LOG...\n       ac conversations show STORE SESSION [EVENT_ID]\n       ac conversations export STORE SESSION";

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help"] | ["-h"] => println!("{USAGE}"),
        ["import-codex", root, paths @ ..] if !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            let receipts = import_codex(Path::new(root), &paths)?;
            let output = serde_json::to_string_pretty(&receipts)?;
            writeln!(std::io::stdout().lock(), "{output}")
                .map_err(|error| format!("import committed, but its receipt could not be delivered ({error}); retry the same inputs to recover the receipt"))?;
        }
        ["show", root, session] => {
            println!(
                "{}",
                serde_json::to_string_pretty(&read(Path::new(root), session, None)?)?
            );
        }
        ["show", root, session, event] => {
            println!(
                "{}",
                serde_json::to_string_pretty(&read(Path::new(root), session, Some(event))?)?
            );
        }
        ["export", root, session] => {
            print!("{}", markdown(&read(Path::new(root), session, None)?));
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
