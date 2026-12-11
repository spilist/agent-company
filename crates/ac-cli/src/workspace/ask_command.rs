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
    let mut command = serde_json::json!({"operation":"question", "thread":thread, "basis": sent_basis, "body":body, "options":options, "respondent":"commander", "affects":[], "supersedes":null});
    let request = serde_json::json!({"key": key, "command": command});
    let mut receipt = client::json_call(
        &endpoint,
        Path::new(&credential),
        "commands",
        Some(&request),
    );
    let ask_landed = || -> Option<(String, bool)> {
        client::call(&endpoint, Path::new(&credential), "state", None)
            .ok()
            .and_then(|view| {
                let qs = view["questions"].as_array()?;
                qs.iter()
                    .find(|q| {
                        q["id"].as_str() == Some(&key)
                            && q["thread"].as_str() == Some(thread)
                            && q["body"].as_str() == Some(body)
                    })
                    .map(|q| q["id"].as_str().unwrap_or("").to_string())
            })
            .and_then(|id| {
                client::call(&endpoint, Path::new(&credential), "state", None)
                    .ok()
                    .and_then(|view| {
                        let is_open = view["decisions"]
                            .as_array()?
                            .iter()
                            .any(|d| d["question"].as_str() == Some(&id));
                        Some((id, is_open))
                    })
            })
    };
    if let Err(error) = &receipt {
        let msg = error.to_string();
        if msg.contains("already identifies different input") {
            if let Some((qid, is_open)) = ask_landed()
                && is_open
            {
                writeln!(std::io::stdout().lock(), "{}", serde_json::to_string_pretty(&serde_json::json!({"key": key, "operation": "question", "thread": thread, "question": qid}))?).map_err(|_| "Receipt delivery failed; retry the identical request before taking another action")?;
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
                command = serde_json::json!({"operation":"question", "thread":thread, "basis": current_basis, "body":body, "options":options, "respondent":"commander", "affects":[], "supersedes":null});
                let retry = serde_json::json!({"key": key, "command": command});
                receipt =
                    client::json_call(&endpoint, Path::new(&credential), "commands", Some(&retry));
                if receipt.is_err()
                    && receipt
                        .as_ref()
                        .err()
                        .map(|e| e.to_string().contains("already identifies different input"))
                        .unwrap_or(false)
                    && let Some((qid, is_open)) = ask_landed()
                    && is_open
                {
                    writeln!(std::io::stdout().lock(), "{}", serde_json::to_string_pretty(&serde_json::json!({"key": key, "operation": "question", "thread": thread, "question": qid}))?).map_err(|_| "Receipt delivery failed; retry the identical request before taking another action")?;
                    return Ok(());
                }
            }
        }
    }
    let receipt = receipt.map_err(|error| {
        format!("{error}; retry the same thread and text with AC_REPLY_KEY={key}")
    })?;
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::to_string_pretty(&receipt)?
    )
    .map_err(|e| format!("{e}; retry the same thread and text with AC_REPLY_KEY={key}"))?;
    Ok(())
}
