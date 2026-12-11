use super::*;
use std::path::Path;

fn upload(endpoint: &str, credential: &Path, path: &str) -> Result<String> {
    let bytes = std::fs::read(path)?;
    let (agent, url, key) = client::connection(endpoint, credential, "images", 30)?;
    let mut response = agent
        .post(&url)
        .header("authorization", &key)
        .send(&bytes[..])?;
    let value: serde_json::Value = response.body_mut().read_json()?;
    if !response.status().is_success() {
        return Err("Image upload was refused".into());
    }
    value["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "Image upload returned no digest".into())
}

fn ask_view(
    endpoint: &str,
    credential: &Path,
    thread: &str,
) -> Result<(serde_json::Value, Option<String>)> {
    let view = client::call(endpoint, credential, "state", None)?;
    let basis = view["threads"]
        .as_array()
        .and_then(|threads| {
            threads
                .iter()
                .find(|t| t["id"] == thread)
                .map(|t| t["basis"].clone())
        })
        .ok_or_else(|| -> Box<dyn std::error::Error> {
            format!("Conversation {thread} not found").into()
        })?;
    let supersede = view["questions"].as_array().and_then(|questions| {
        questions
            .iter()
            .find(|q| {
                q["thread"] == thread
                    && q["answer"].is_null()
                    && q["superseded_by"].is_null()
                    && matches!(q["state"].as_str(), Some("stale") | Some("mending"))
            })
            .and_then(|q| q["id"].as_str().map(str::to_string))
    });
    Ok((basis, supersede))
}

fn question_stale(endpoint: &str, credential: &Path, thread: &str, id: &str) -> bool {
    let Ok(view) = client::call(endpoint, credential, "state", None) else {
        return false;
    };
    view["questions"].as_array().is_some_and(|questions| {
        questions
            .iter()
            .find(|q| q["id"] == id)
            .is_some_and(|q| q["thread"] == thread && q["state"] == "stale")
    })
}

pub fn run(
    thread: &str,
    body: &str,
    options: &[String],
    grounds: Option<&str>,
    grounds_page_file: Option<&str>,
    images: &[String],
    image_files: &[String],
) -> Result<()> {
    crate::journal::store::validate_key(thread)?;
    // Read and validate the evidence page before upload or receipt minting, so a
    // missing or oversize file fails as a certain refusal before any side effect.
    let grounds_page_text: Option<String> = grounds_page_file
        .map(|path| {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("--grounds-page could not be read: {e}"))?;
            if bytes.len() > 262144 {
                return Err("Question grounds page must contain at most 262144 bytes".into());
            }
            String::from_utf8(bytes)
                .map_err(|_| "Question grounds page must be UTF-8 HTML".to_string())
        })
        .transpose()?;
    let (endpoint, credential) = reply_config::read(thread)?;
    let mut image_ids: Vec<String> = Vec::new();
    for id in images {
        image_ids.push(id.clone());
    }
    for path in image_files {
        image_ids.push(upload(&endpoint, Path::new(&credential), path)?);
    }
    if image_ids.len() > 8 {
        return Err("Keep a question to at most eight images".into());
    }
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
    let (sent_basis, sent_supersede) = ask_view(&endpoint, Path::new(&credential), thread)?;
    let send = |basis: serde_json::Value, supersedes: &Option<String>| {
        let mut command = serde_json::json!({"operation":"question", "thread":thread, "basis": basis, "body":body, "options":options, "respondent":"commander", "affects":[], "supersedes":supersedes});
        if let Some(grounds) = grounds {
            command["grounds"] = serde_json::json!(grounds);
        }
        if let Some(page) = &grounds_page_text {
            command["grounds_page"] = serde_json::json!(page);
        }
        if !image_ids.is_empty() {
            command["images"] = serde_json::json!(image_ids);
        }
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
        let lower = text.to_ascii_lowercase();
        // An old server that rejects --grounds (unknown field) is a certain
        // refusal, never an uncertain outcome: do not send the reader retrying.
        if lower.contains("unknown field") || lower.contains("unknown ask argument") {
            return text.into();
        }
        if lower.contains("uncertain")
            || lower.contains("outcome unknown")
            || lower.contains("sync failed")
        {
            format!("{text}; retry the same thread and text with AC_REPLY_KEY={key}").into()
        } else {
            text.into()
        }
    };
    let receipt = match send(sent_basis.clone(), &sent_supersede) {
        Ok(receipt) => receipt,
        Err(error)
            if error
                .to_string()
                .contains("The authenticated actor lacks authority") =>
        {
            let (current_basis, current_supersede) =
                ask_view(&endpoint, Path::new(&credential), thread)?;
            if sent_basis == current_basis && sent_supersede == current_supersede {
                return Err(hint(error));
            }
            send(current_basis, &current_supersede).map_err(hint)?
        }
        Err(error) => return Err(hint(error)),
    };
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::to_string_pretty(&receipt)?
    )
    .map_err(|e| format!("{e}; retry the same thread and text with AC_REPLY_KEY={key}"))?;
    let landed = receipt["id"]
        .as_str()
        .or_else(|| receipt["result"]["object"]["id"].as_str())
        .or_else(|| receipt["result"]["id"].as_str())
        .map(str::to_string);
    if let Some(id) = landed
        && question_stale(&endpoint, Path::new(&credential), thread, &id)
    {
        eprintln!(
            "The retried question {id} is stale; ask again without AC_REPLY_KEY to supersede it."
        );
    }
    Ok(())
}
