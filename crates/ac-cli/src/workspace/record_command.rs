use super::*;
use serde_json::{Value, json};
use std::path::Path;

fn state(thread: &str) -> Result<(String, String, Value)> {
    crate::journal::store::validate_key(thread)?;
    let (endpoint, credential) = reply_config::read(thread)?;
    let view = client::call(&endpoint, Path::new(&credential), "state", None)?;
    Ok((endpoint, credential, view))
}

fn find_thread<'a>(view: &'a Value, id: &str) -> Result<&'a Value> {
    view["threads"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == id))
        .ok_or_else(|| "The live workspace does not contain this thread".into())
}

fn latest_commander(view: &Value, thread: &str) -> Result<(String, Value)> {
    view["comments"]
        .as_array()
        .and_then(|rows| {
            rows.iter()
                .rev()
                .find(|row| row["thread"] == thread && row["actor"] == "commander")
        })
        .map(|row| {
            (
                row["id"].as_str().unwrap_or_default().to_owned(),
                row["source"].clone(),
            )
        })
        .ok_or_else(|| "This thread has no commander comment; name --source explicitly".into())
}

fn mission_revision(view: &Value, id: &str) -> Result<u64> {
    view["journal"]["missions"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == id))
        .and_then(|row| row["revisions"].as_array())
        .and_then(|rows| rows.last())
        .and_then(|row| row["revision"].as_u64())
        .ok_or_else(|| "The live workspace does not contain this mission".into())
}

fn request_key() -> Result<String> {
    let key = match std::env::var("AC_REPLY_KEY") {
        Ok(key) => key,
        Err(std::env::VarError::NotPresent) => {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).map_err(|_| "Cannot generate request identity")?;
            format!(
                "command-{}",
                bytes
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            )
        }
        Err(error) => return Err(error.into()),
    };
    crate::journal::store::validate_key(&key)?;
    Ok(key)
}

fn send(thread: &str, command: Value) -> Result<()> {
    let (endpoint, credential, view) = state(thread)?;
    let mut command = command;
    if command.get("basis").is_some() && command["basis"].is_null() {
        command["basis"] = find_thread(&view, thread)?["basis"].clone();
    }
    let request = json!({"key":request_key()?, "command":command});
    let receipt = client::json_call(
        &endpoint,
        Path::new(&credential),
        "commands",
        Some(&request),
    )?;
    print(&receipt)
}

fn option<'a>(tail: &'a [&'a str], name: &str) -> Result<Option<&'a str>> {
    let mut found = None;
    let mut index = 0;
    while index < tail.len() {
        if tail[index] != name {
            index += 1;
            continue;
        }
        if found.is_some() || index + 1 >= tail.len() {
            return Err(format!("Give {name} once with a value").into());
        }
        found = Some(tail[index + 1]);
        index += 2;
    }
    Ok(found)
}

fn known(tail: &[&str], names: &[&str]) -> Result<()> {
    if tail
        .chunks(2)
        .any(|pair| pair.len() != 2 || !names.contains(&pair[0]))
    {
        return Err("Unknown or incomplete command option".into());
    }
    Ok(())
}

pub fn work(
    thread: &str,
    title: &str,
    requirements: &str,
    consumer: &str,
    tail: &[&str],
) -> Result<()> {
    known(tail, &["--mission", "--session", "--repository"])?;
    let mission = option(tail, "--mission")?.ok_or("work requires --mission MISSION")?;
    let (_, _, view) = state(thread)?;
    let revision = mission_revision(&view, mission)?;
    let mut command = json!({"operation":"work","thread":thread,"basis":null,"mission":mission,"mission_revision":revision,"title":title,"requirements":requirements,"consumer":consumer,"session":option(tail,"--session")?});
    if let Some(repository) = option(tail, "--repository")? {
        command["repository"] = json!(repository);
    }
    send(thread, command)
}

pub fn interpret(thread: &str, title: &str, intent: &str, tail: &[&str]) -> Result<()> {
    known(tail, &["--mission", "--source", "--reason", "--repository"])?;
    let (_, _, view) = state(thread)?;
    let source = match option(tail, "--source")? {
        Some(id) => view["comments"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["id"] == id))
            .map(|row| row["source"].clone())
            .ok_or("Unknown source comment")?,
        None => latest_commander(&view, thread)?.1,
    };
    let (mission, revision) = match option(tail, "--mission")? {
        Some(id) => (json!(id), json!(mission_revision(&view, id)?)),
        None => (Value::Null, Value::Null),
    };
    let mut command = json!({"operation":"interpret","thread":thread,"basis":null,"mission":mission,"mission_revision":revision,"title":title,"intent":intent,"source":source,"reason":option(tail,"--reason")?.unwrap_or("Record the commander's intent")});
    if let Some(repository) = option(tail, "--repository")? {
        command["repository"] = json!(repository);
    }
    send(thread, command)
}

pub fn promise(thread: &str, body: &str, deadline: &str, tail: &[&str]) -> Result<()> {
    known(
        tail,
        &[
            "--source",
            "--observation",
            "--utterance",
            "--outcome-kind",
            "--outcome-reference",
            "--outcome-phase",
        ],
    )?;
    let (_, _, view) = state(thread)?;
    let mut command =
        json!({"operation":"promise","thread":thread,"body":body,"deadline":deadline});
    let source = option(tail, "--source")?;
    let observation = option(tail, "--observation")?;
    match (source, observation) {
        (Some(_), Some(_)) => {
            return Err("Use either --source or --observation, not both".into());
        }
        (Some(id), None) => command["source"] = json!(id),
        (None, Some(encoded)) => {
            let mut fields = encoded.splitn(3, ':');
            let (Some(session), Some(event), Some(snapshot)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return Err("Use --observation SESSION:EVENT:SNAPSHOT".into());
            };
            command["source"] = Value::Null;
            command["source_observation"] =
                json!({"session":session,"event":event,"snapshot":snapshot});
        }
        (None, None) => command["source"] = json!(latest_commander(&view, thread)?.0),
    }
    if let Some(utterance) = option(tail, "--utterance")? {
        command["utterance"] = json!(utterance);
    }
    for (flag, field) in [
        ("--outcome-kind", "outcome_kind"),
        ("--outcome-reference", "outcome_reference"),
        ("--outcome-phase", "outcome_phase"),
    ] {
        if let Some(value) = option(tail, flag)? {
            command[field] = json!(value);
        }
    }
    send(thread, command)
}

pub fn message_outcome(
    thread: &str,
    source: &str,
    kind: &str,
    reference: &str,
    tail: &[&str],
) -> Result<()> {
    known(tail, &["--reason"])?;
    let mut command = json!({"operation":"message_outcome","thread":thread,"source":source,"kind":kind,"reference":reference});
    if let Some(reason) = option(tail, "--reason")? {
        command["reason"] = json!(reason);
    }
    send(thread, command)
}

pub fn dismiss_finding(thread: &str, finding: &str, reason: &str) -> Result<()> {
    crate::journal::store::validate_key(thread)?;
    let (endpoint, credential) = reply_config::read(thread)?;
    let request = json!({
        "key": request_key()?,
        "command": {
            "operation": "dismiss_promise_finding",
            "thread": thread,
            "finding": finding,
            "reason": reason
        }
    });
    let receipt = client::json_call(
        &endpoint,
        Path::new(&credential),
        "commands",
        Some(&request),
    )?;
    print(&receipt)
}
