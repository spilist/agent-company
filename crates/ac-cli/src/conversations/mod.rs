mod context_hook;
mod generated;
mod last;
mod launcher;
mod lineage;
mod migrate;
mod reader;
mod snapshot;
mod sources;
mod statements;
mod store;
mod view;

use serde::Serialize;
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

pub use ac_agents::Event;
pub(crate) use ac_agents::{citable, record as decode_record};
pub(crate) use context_hook::input_db_path;
pub(crate) use last::{LastTurn, last_turn};
pub(crate) use launcher::{retire_session_state, retire_slot_hooks};
pub(crate) use reader::{exact_index, snapshot_agent};
pub use reader::{history, read};
pub use sources::{Stored, open_snapshot};
pub use statements::{Found, Statement, statements};
pub use store::{import, select};
pub use view::markdown;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Serialize)]
pub struct Source {
    pub snapshot: String,
    pub line: i64,
    #[serde(skip)]
    pub agent: Option<String>,
    #[serde(skip)]
    pub(super) path: Option<String>,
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
    /// What storing the bytes did: known, refer, extend, by_length, open or apart.
    pub stored: &'static str,
    pub container: i64,
    pub added_bytes: u64,
    /// The earlier container of this source that these bytes do not continue.
    pub apart_from: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SelectionReceipt {
    pub session: String,
    pub head: String,
    pub imports: Vec<Receipt>,
}

pub const USAGE: &str = "usage: ac conversations import AGENT STORE LOG...\n       ac conversations select AGENT STORE EXPECTED_HEAD_OR_none HEAD_LOG ANCESTOR_LOG...\n       ac conversations show STORE SESSION [EVENT_ID]\n       ac conversations history STORE SESSION [EVENT_ID]\n       ac conversations export STORE SESSION [--history]\n       ac conversations migrate-sources STORE [--check|--apply|--drop-originals]\n       ac conversations statements STORE SESSION [--deliveries WORKSPACE_STORE] [--sender person|sent-by-ac|automated|unknown] [--json] [--status]\n       ac conversations build-hook\n       ac conversations launch|pending AGENT\n       ac conversations context-hook AGENT\n       ac conversations recent [BEFORE_ID]\n       ac conversations goal GOAL [BEFORE_ID]\n       ac conversations inputs SESSION [AFTER_ID]\n       ac conversations input SESSION ID [OFFSET]";

const HELP: &str = "Preserve agent sessions' messages and read their selected or historical context.

  import        Archive explicit logs of AGENT and print snapshot receipts; leave the selected
                head unchanged. An agent whose logs record no lineage has no selection, so views
                of its sessions report archive membership as unknown.
  select        Import and select the supplied head with its retained-history ancestors atomically.
  show          Print selected JSON, or the full archive if no head has been selected.
  history       Print every preserved version, including messages excluded by prompt edits.
  export        Print Markdown; --history includes excluded messages.
  migrate-sources  Report, build or finish the move of stored snapshots into one container per
                source log; see below.
  statements    Print a person's messages of a session from the archive, in order, each with its
                time, event identity and full original text, and nothing else. First catch up
                the archive from every source log recorded for SESSION by the local prompt hook.
  build-hook    Build and select the verified context generation in the checkout root.
  launch        Run the verified generation for a prompt or session event.
  pending       Forward stdin only if this session has a pending marker.
  context-hook  Read the hook event of AGENT's CLI from stdin; preserve the input, or recover
                recent inputs after compaction, resume or a new session in the same checkout.
  recent        Read the newest local prompt evidence across sessions in this checkout.
  goal          Read local prompts captured across checkouts with AC_CONTEXT_GOAL=GOAL.
                Set the label when starting the client. Follow next_before for older entries.
                Use recent anywhere in the checkout to discover unlabeled side conversations.
                Capture order does not establish intent, selection, human authorship or approval.
  inputs        Read captured input history in pages; selected-lineage membership is unknown.
  input         Read one captured input in character-offset chunks, without inferring membership.

AGENT names the adapter that reads the CLI's logs and hook events, one of: {AGENTS}. STORE is a
persistent directory outside the source checkout. SESSION is the provider's thread ID. EVENT_ID limits a read to that event and up to two neighbors on each side.
Read HEAD_LOG from the agent's authoritative thread state, then supply every referenced
ancestor. Filenames and import order do not select the live conversation.
Use none for the first EXPECTED_HEAD; otherwise use head from the previous selection
receipt or show output. A stale head is rejected; inspect it before choosing again.

statements reads every archived user message of SESSION, rewound branches included, and keeps
those whose provider row records a person, carries no provider mark and names no delivery. A
message naming a delivery that WORKSPACE_STORE (default STORE) records for that session is sent by
ac, once per delivery; a repeated or foreign-session delivery, a row without any mark, and any
named delivery when no delivery table can be read are unknown.
--sender prints another class instead. Plain output is a heading line `## TIME EVENT_ID` and the
text in a fence longer than any backtick run in it; --json prints an array of time, event and text.
Without a delivery table one line on stderr says so. The provider's record of a person is not
proof of one: text another program types into a terminal is recorded as a person's and returned
as a person's, which in sessions from before deliveries existed includes agent briefs.
--status prints a JSON object with session, the same statements array, and freshness
(read_through, captured_later, captures, sources, deliveries_read, unread). The captures field
counts matched receipts by sender, lists receipts the source log accounts for without an archived
event under unarchived (automated by a recorded mark, or withdrawn from the queue before delivery)
and lists unmatched_ids for inspection with conversations input.
Plain and --json output keep their existing shape. A coverage warning goes to stderr when
freshness cannot be verified as current. The read covers the archive
after catching up from the hook-recorded source logs; missing or unreadable hook, source,
delivery or archive coverage is reported as unknown, never as no speech.

Each source log is stored once, as a container that imports only append to; a snapshot is a
length into it with its SHA-256. A receipt's `stored` says what the import did: known (already
recorded), refer or by_length (the container already holds these bytes), extend (added_bytes were
appended), open (first container of this source) or apart (the bytes do not continue container
apart_from, or its file holds other bytes past what this database recorded, so they were stored
whole in a new one and nothing was mixed). An import hashes the
source once and does not read the container; migrate-sources --check reads everything back.

migrate-sources without an option, or with --check, writes nothing: it reads every snapshot and
every source digest that STORE/journal.sqlite3 cites through the archive's reader and reports the
original DIGEST.jsonl files, the containers, files no snapshot names, and what --drop-originals
would free. --apply builds containers from the original files and keeps the originals; run it
again after an interruption. It also rebuilds a container that no longer verifies from an original
that does. Both exit with status 1 when anything failed to verify. --drop-originals removes the
original files, only when everything has just verified from containers; it is the one step the
tool cannot undo, and executables from before containers can no longer verify a source or
continue an import afterwards. Stop the agent-company-* units and copy both databases and sources
first; the order of steps is in the Conversation Contract under Stored sources. An older database
put back beside newer containers is safe to import into: no container file is replaced or
overwritten with different bytes.

Writes preserve old snapshots. Retry identical inputs to recover a lost receipt.
Receipts report deferred_bytes when a writer has not finished its last record;
repeat the import after it finishes. Unsupported lineage is rejected explicitly.";

fn agents() -> String {
    ac_agents::ids().collect::<Vec<_>>().join(", ")
}

pub fn run(args: &[String]) -> Result<bool> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"]
        | [
            "recent" | "goal" | "import" | "select" | "show" | "history" | "export" | "statements"
            | "migrate-sources",
            "--help" | "-h",
        ] => println!("{USAGE}\n\n{}", HELP.replace("{AGENTS}", &agents())),
        ["import", agent, root, paths @ ..] if !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            deliver_receipt(&import(agent, Path::new(root), &paths)?)?;
        }
        [old, root, paths @ ..] if old.starts_with("import-") && !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            deliver_receipt(&import(&old[7..], Path::new(root), &paths)?)?;
        }
        ["migrate-sources", root, options @ ..] if options.len() <= 1 => {
            let root = Path::new(root);
            let report = match options.first().copied() {
                None | Some("--check") => migrate::check(root)?,
                Some("--apply") => migrate::apply(root)?,
                Some("--drop-originals") => migrate::drop_originals(root)?,
                Some(_) => return Err(USAGE.into()),
            };
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(report.clean());
        }
        ["build-hook"] => launcher::build()?,
        [action @ ("launch" | "pending"), provider] => {
            launcher::launch(provider, *action == "pending")
        }
        ["context-hook", provider] => context_hook::run(provider)?,
        ["context-hook-version"] => println!("3"),
        ["recent", cursor @ ..] if cursor.len() <= 1 => context_hook::read_recent(None, cursor)?,
        ["goal", goal, cursor @ ..] if cursor.len() <= 1 => {
            context_hook::read_recent(Some(goal), cursor)?
        }
        ["inputs", session] => context_hook::read_inputs(session, 0)?,
        ["inputs", session, after] => context_hook::read_inputs(session, after.parse()?)?,
        ["input", session, id] => context_hook::read_input(session, id.parse()?, 0)?,
        ["input", session, id, offset] => {
            context_hook::read_input(session, id.parse()?, offset.parse()?)?
        }
        ["select", agent, root, expected, paths @ ..] if !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            let expected = (*expected != "none").then_some(*expected);
            deliver_receipt(&select(agent, Path::new(root), expected, &paths)?)?;
        }
        [old, root, expected, paths @ ..] if old.starts_with("select-") && !paths.is_empty() => {
            let paths: Vec<_> = paths.iter().map(PathBuf::from).collect();
            let expected = (*expected != "none").then_some(*expected);
            deliver_receipt(&select(&old[7..], Path::new(root), expected, &paths)?)?;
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
        ["statements", root, session, options @ ..] => {
            let (mut deliveries, mut sender, mut json, mut status) =
                (*root, "person", false, false);
            let mut options = options.iter();
            while let Some(option) = options.next() {
                match *option {
                    "--json" => json = true,
                    "--status" => status = true,
                    "--deliveries" => deliveries = options.next().ok_or(USAGE)?,
                    "--sender" => sender = options.next().ok_or(USAGE)?,
                    _ => return Err(USAGE.into()),
                }
            }
            let sender = serde_json::from_value(Value::String(sender.replace('-', "_")))
                .map_err(|_| USAGE)?;
            let outcome =
                statements::read_fresh(Path::new(root), Path::new(deliveries), session, sender)?;
            if !outcome.found.deliveries_read {
                eprintln!(
                    "No delivery table was read from {deliveries}; a message naming a delivery is unknown, not sent by ac."
                );
            }
            for warning in statements::warnings(&outcome.freshness) {
                eprintln!("{warning}");
            }
            let found = outcome.found.statements;
            if status {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&statements::status(
                        session,
                        found,
                        outcome.freshness
                    ))?
                );
            } else if json {
                println!("{}", serde_json::to_string_pretty(&found)?);
            } else {
                print!("{}", statements::plain(&found));
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(true)
}

fn deliver_receipt(receipt: &impl Serialize) -> Result<()> {
    let output = serde_json::to_string_pretty(receipt)?;
    let value = serde_json::to_value(receipt)?;
    for import in value
        .get("imports")
        .unwrap_or(&value)
        .as_array()
        .into_iter()
        .flatten()
    {
        if !import["apart_from"].is_null() {
            eprintln!(
                "Snapshot {} does not continue container {} of its source; it was stored whole as container {}.",
                import["snapshot"], import["apart_from"], import["container"]
            );
        }
    }
    writeln!(std::io::stdout().lock(), "{output}")
        .map_err(|error| format!("import committed, but its receipt could not be delivered ({error}); retry the same inputs to recover the receipt"))?;
    Ok(())
}

#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare("conversations", &[("conversations", generated::rule)]);
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod test_support;
