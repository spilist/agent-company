pub(crate) mod generated;
pub(crate) mod intent;
mod operations;
pub(crate) mod outcomes;
mod source_record;
pub(crate) mod store;
pub(crate) mod types;

pub(crate) use operations::{evidence, numbered_condition};
use std::{fs, io::Write, path::Path};
pub use store::{apply, show};
pub use types::{
    Command, Evidence, Expected, Gate, GateStatus, GoalOutcome, Journal, MissionOutcome, Receipt,
    Request, Source, Verdict,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "usage: ac journal apply STORE REQUEST.json
       ac journal show STORE [TASK]
       ac journal rules

Trace preserved intent through missions, tasks, sorties, reports and consumer assessments.

  apply   Commit a typed JSON request and its receipt in one SQLite transaction.
  show    Print a consistent JSON snapshot, including originals and historical records.
  rules   Print the state rules derived from the Lean contract.

STORE is a persistent directory outside the checkout. Import the original conversation
into that same store with ac conversations import before creating a mission.
REQUEST contains key, actor and command; command.operation selects mission, task,
claim, report, wait, assess, cancel, revise or revise_mission. See Journal Contract.md
beside the journal implementation for request examples and the trust boundary.

Read the current mission revision, task revision and generation with show; pass them
in expected for task mutations. A claim receipt supplies the new sortie generation.
The request key identifies new objects and is immutable. Retry identical input with
the same key to recover a lost receipt. A replay is the original receipt, not current state.
Rejected requests make no changes. A new intended operation must use a new key.

Only the task's named consumer can assess its current delivered report. Local callers
are trusted to identify the real actor and authority; this CLI does not authenticate them.
Waiting and uncertain reports require a reason and observable resumption condition.
This journal records evidence; it does not execute or retry external mutations.

Exit status: 0 success, 2 invalid input, stale state or unavailable operation.";

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"] | ["apply" | "show" | "rules", "--help" | "-h"] => println!("{HELP}"),
        ["rules"] => print!("{}", generated::RULES),
        ["apply", root, path] => {
            let request = serde_json::from_slice(&fs::read(path)?)?;
            let receipt = apply(Path::new(root), &request)?;
            writeln!(std::io::stdout().lock(), "{}", serde_json::to_string_pretty(&receipt)?)
                .map_err(|e| format!("Journal committed but receipt delivery failed ({e}); retry the identical request."))?;
        }
        ["show", root, tail @ ..] if tail.len() <= 1 => {
            let journal = show(Path::new(root), tail.first().copied())?;
            println!("{}", serde_json::to_string_pretty(&journal)?);
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_transaction_that_records_nothing_leaves_the_store_unchanged_for_its_readers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.sqlite3");
        let mut db = crate::storage::database(&path).unwrap();
        super::store::begin(&mut db).unwrap().commit().unwrap();
        let reader = crate::storage::database(&path).unwrap();
        let version = || {
            reader
                .query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        let before = version();
        super::store::begin(&mut db).unwrap().commit().unwrap();
        assert_eq!(version(), before);
    }
}
