use super::{Result, client, named};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

// The same request is persisted before transmission so an uncertain send can be replayed.
pub(super) fn trust_question(
    store: &Path,
    endpoint: &str,
    starter: &Path,
    name: &str,
    files: &Path,
    record: &Value,
    view: &Value,
) -> Result<()> {
    trust_question_impl(store, endpoint, starter, (name, files), record, view, true)
}

fn trust_question_impl(
    store: &Path,
    endpoint: &str,
    starter: &Path,
    worker: (&str, &Path),
    record: &Value,
    view: &Value,
    rebase: bool,
) -> Result<()> {
    let (name, files) = worker;
    let start = record["request"]
        .as_str()
        .ok_or("Worker has no start identity")?;
    let identity = crate::storage::digest(start.as_bytes());
    let prefix = format!("trust-{}-", &identity[..24]);
    let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
    if db
        .prepare("SELECT 1 FROM workspace_questions WHERE id GLOB ?1")?
        .exists([format!("{prefix}*")])?
    {
        return Ok(());
    }
    let path = files.join("trust-question.json");
    let thread =
        named(&view["threads"], "id", &record["task"]).ok_or("The task has no conversation")?;
    let request: Value = if path.exists() {
        serde_json::from_slice(&fs::read(&path)?)?
    } else {
        let digest = crate::storage::digest(&serde_json::to_vec(&thread["basis"])?);
        let key = format!("{prefix}{}", &digest[..16]);
        let body = format!(
            "Worker {name} is stopped at the {} folder trust dialog on this machine. Commander consent is needed before ac may configure slot trust; if consent was already given, please have main check the configuration.",
            record["agent"].as_str().unwrap_or("CLI")
        );
        let request = json!({"key":key,"command":{"operation":"question","thread":record["task"],"basis":thread["basis"],"body":body,"options":[],"respondent":"commander","affects":[],"supersedes":null}});
        let mut temporary = tempfile::NamedTempFile::new_in(files)?;
        temporary.write_all(&serde_json::to_vec(&request)?)?;
        temporary.as_file().sync_all()?;
        match temporary.persist_noclobber(&path) {
            Ok(_) => {
                fs::File::open(files)?.sync_all()?;
                request
            }
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                serde_json::from_slice(&fs::read(&path)?)?
            }
            Err(error) => return Err(error.error.into()),
        }
    };
    match client::acting_call(endpoint, starter, None, "commands", Some(&request)) {
        Ok(_) => (),
        Err(error) => {
            // A 4xx is an authoritative refusal. Only discard a refused request after a fresh
            // read proves its basis changed; uncertain outcomes keep their exact key and body.
            if rebase && error.is::<client::Refused>() {
                let fresh = client::json_call(endpoint, starter, client::WORKERS, None)?;
                let current = named(&fresh["threads"], "id", &record["task"])
                    .ok_or("The task has no conversation")?;
                if current["basis"] != request["command"]["basis"] {
                    fs::remove_file(&path)?;
                    return trust_question_impl(
                        store, endpoint, starter, worker, record, &fresh, false,
                    );
                }
            }
            return Err(error);
        }
    }
    Ok(())
}
