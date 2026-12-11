use super::*;
use std::path::Path;

pub fn run(thread: &str, body: &str, options: &[String]) -> Result<()> {
    crate::journal::store::validate_key(thread)?;
    let (endpoint, credential) = reply_config::read(thread)?;
    let key = match std::env::var("AC_REPLY_KEY") {
        Ok(key) => key,
        Err(std::env::VarError::NotPresent) => {
            let mut bytes = [0u8; 16];
            getrandom::fill(&mut bytes).map_err(|_| "Cannot generate reply identity")?;
            format!(
                "ask-{}",
                bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
            )
        }
        Err(error) => return Err(error.into()),
    };
    crate::journal::store::validate_key(&key)?;
    let ask_basis = || -> Result<serde_json::Value> {
        let view = client::call(&endpoint, Path::new(&credential), "state", None)?;
        view["threads"]
            .as_array()
            .and_then(|threads| {
                threads
                    .iter()
                    .find(|t| t["id"] == *thread)
                    .map(|t| t["basis"].clone())
            })
            .ok_or_else(|| format!("Conversation {thread} not found").into())
    };
    let sent_basis = ask_basis()?;
    let command = serde_json::json!({"operation":"question", "thread":thread, "basis": sent_basis, "body":body, "options":options, "respondent":"commander", "affects":[], "supersedes":null});
    let request = serde_json::json!({"key": key, "command": command});
    let mut receipt = client::json_call(
        &endpoint,
        Path::new(&credential),
        "commands",
        Some(&request),
    );
    // A keyed retry whose basis has moved is refused as different input even
    // though the original ask already landed. The question is still in
    // `questions` under this key (the asker sees it because the thread is
    // routed to them), so return its receipt whatever its answer state.
    // Checking `decisions` here never works: a worker asker never lists its
    // own question there, so the check would always miss and open a second
    // decision after an answer.
    let ask_landed = || -> Option<String> {
        client::call(&endpoint, Path::new(&credential), "state", None)
            .ok()
            .and_then(|view| {
                view["questions"].as_array().and_then(|qs| {
                    qs.iter()
                        .find(|q| {
                            q["id"].as_str() == Some(&key)
                                && q["thread"].as_str() == Some(thread)
                                && q["body"].as_str() == Some(body)
                        })
                        .and_then(|q| q["id"].as_str().map(str::to_string))
                })
            })
    };
    if let Err(error) = &receipt {
        let msg = error.to_string();
        if msg.contains("already identifies different input") {
            if let Some(qid) = ask_landed() {
                let doc = serde_json::json!({"key": key, "operation": "question", "thread": thread, "question": qid});
                writeln!(
                    std::io::stdout().lock(),
                    "{}",
                    serde_json::to_string_pretty(&doc)?
                )
                .map_err(|_| "Receipt delivery failed; retry the identical request before taking another action")?;
                return Ok(());
            }
            let fresh_key = {
                let mut bytes = [0u8; 16];
                getrandom::fill(&mut bytes).map_err(|_| "Cannot generate reply identity")?;
                format!(
                    "ask-{}",
                    bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
                )
            };
            crate::journal::store::validate_key(&fresh_key)?;
            let fresh_basis = ask_basis()?;
            let fresh_cmd = serde_json::json!({"operation":"question", "thread":thread, "basis": fresh_basis, "body":body, "options":options, "respondent":"commander", "affects":[], "supersedes":null});
            let fresh_req = serde_json::json!({"key": fresh_key, "command": fresh_cmd});
            receipt = client::json_call(
                &endpoint,
                Path::new(&credential),
                "commands",
                Some(&fresh_req),
            );
        } else if msg.contains("The authenticated actor lacks authority") {
            let current_basis = ask_basis()?;
            if sent_basis != current_basis {
                let command = serde_json::json!({"operation":"question", "thread":thread, "basis": current_basis, "body":body, "options":options, "respondent":"commander", "affects":[], "supersedes":null});
                let retry = serde_json::json!({"key": key, "command": command});
                receipt =
                    client::json_call(&endpoint, Path::new(&credential), "commands", Some(&retry));
                if receipt.is_err()
                    && receipt
                        .as_ref()
                        .err()
                        .map(|e| e.to_string().contains("already identifies different input"))
                        .unwrap_or(false)
                    && let Some(qid) = ask_landed()
                {
                    let doc = serde_json::json!({"key": key, "operation": "question", "thread": thread, "question": qid});
                    writeln!(
                        std::io::stdout().lock(),
                        "{}",
                        serde_json::to_string_pretty(&doc)?
                    )
                    .map_err(|_| "Receipt delivery failed; retry the identical request before taking another action")?;
                    return Ok(());
                }
            }
        }
    }
    // A refusal (e.g. missing manage) cannot be fixed by retrying the same
    // key, so the retry hint is only for uncertain and different-input outcomes.
    let receipt = receipt.map_err(|error| {
        let text = error.to_string();
        if text.contains("lacks authority") {
            text
        } else {
            format!("{text}; retry the same thread and text with AC_REPLY_KEY={key}")
        }
    })?;
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::to_string_pretty(&receipt)?
    )
    .map_err(|e| format!("{e}; retry the same thread and text with AC_REPLY_KEY={key}"))?;
    Ok(())
}
