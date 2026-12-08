mod archive_verify;
mod claude;
mod codex;
mod context_hook;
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

pub(crate) use claude::citable;
pub(crate) use codex::decode as decode_record;
pub(crate) use context_hook::same_source;
pub(crate) use reader::exact_index;
pub use reader::{history, read};
pub use store::{import_claude, import_codex, select_codex};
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

pub const USAGE: &str = "usage: ac conversations import-codex STORE LOG...\n       ac conversations import-claude STORE TRANSCRIPT...\n       ac conversations select-codex STORE EXPECTED_HEAD_OR_none HEAD_LOG ANCESTOR_LOG...\n       ac conversations show STORE SESSION [EVENT_ID]\n       ac conversations history STORE SESSION [EVENT_ID]\n       ac conversations export STORE SESSION [--history]\n       ac conversations context-hook codex|claude\n       ac conversations inputs SESSION [AFTER_ID]\n       ac conversations input SESSION ID [OFFSET]";

const HELP: &str = "Preserve Codex and Claude Code messages and read their selected or historical context.

  import-codex   Archive explicit logs and print snapshot receipts; leave the selected head unchanged.
  import-claude  Archive Claude Code transcripts the same way; their rewound branches are not
                 selected, so views of such a session report archive membership as unknown.
  select-codex   Import and select the supplied head with its retained-history ancestors atomically.
  show          Print selected JSON, or the full archive if no head has been selected.
  history       Print every preserved version, including messages excluded by prompt edits.
  export        Print Markdown; --history includes excluded messages.
  context-hook  Read a Codex or Claude Code hook event from stdin; preserve the input, or recover
                recent inputs after compaction, resume or a new session in the same checkout.
  inputs        Read captured input history in pages; selected-lineage membership is unknown.
  input         Read one captured input in character-offset chunks, without inferring membership.

STORE is a persistent directory outside the source checkout. SESSION is the provider's
thread ID. EVENT_ID limits a read to that event and up to two neighbors on each side.
Read HEAD_LOG from Codex's authoritative thread state, then supply every referenced
ancestor. Filenames and import order do not select the live conversation.
Use none for the first EXPECTED_HEAD; otherwise use head from the previous selection
receipt or show output. A stale head is rejected; inspect it before choosing again.

Writes preserve old snapshots. Retry identical inputs to recover a lost receipt.
Receipts report deferred_bytes when a writer has not finished its last record;
repeat the import after it finishes. Unsupported lineage is rejected explicitly.";

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"]
        | [
            "import-codex" | "import-claude" | "select-codex" | "show" | "history" | "export",
            "--help" | "-h",
        ] => println!("{USAGE}\n\n{HELP}"),
        ["import-codex", root, paths @ ..] if !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            let receipts = import_codex(Path::new(root), &paths)?;
            deliver_receipt(&receipts)?;
        }
        ["import-claude", root, paths @ ..] if !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            deliver_receipt(&import_claude(Path::new(root), &paths)?)?;
        }
        ["context-hook", provider] => context_hook::run(provider)?,
        ["context-hook-version"] => println!("3"),
        ["inputs", session] => context_hook::read_inputs(session, 0)?,
        ["inputs", session, after] => context_hook::read_inputs(session, after.parse()?)?,
        ["input", session, id] => context_hook::read_input(session, id.parse()?, 0)?,
        ["input", session, id, offset] => {
            context_hook::read_input(session, id.parse()?, offset.parse()?)?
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
