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
    let send = |basis: serde_json::Value| {
        let command = serde_json::json!({"operation":"question", "thread":thread, "basis": basis, "body":body, "options":options, "respondent":"commander", "affects":[], "supersedes":null});
        let request = serde_json::json!({"key": key, "command": command});
        client::json_call(
            &endpoint,
            Path::new(&credential),
            "commands",
            Some(&request),
        )
    };
    let hint = |error: Box<dyn std::error::Error>| -> Box<dyn std::error::Error> {
        let text = error.to_string();
        if text.contains("already identifies different input")
            || text.contains("Commit outcome unknown")
            || text.contains("directory sync failed")
        {
            format!("{text}; retry the same thread and text with AC_REPLY_KEY={key}").into()
        } else {
            text.into()
        }
    };
    let receipt = match send(sent_basis.clone()) {
        Ok(receipt) => receipt,
        Err(error)
            if error
                .to_string()
                .contains("The authenticated actor lacks authority") =>
        {
            let current_basis = ask_basis()?;
            if sent_basis == current_basis {
                return Err(hint(error));
            }
            send(current_basis).map_err(hint)?
        }
        Err(error) => return Err(hint(error)),
    };
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::to_string_pretty(&receipt)?
    )
    .map_err(|e| format!("{e}; retry the same thread and text with AC_REPLY_KEY={key}"))?;
    Ok(())
}
