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

pub fn run(thread: &str, body: &str, tail: &[&str]) -> Result<()> {
    let mut options: Vec<String> = Vec::new();
    let mut images: Vec<String> = Vec::new();
    let mut image_files: Vec<String> = Vec::new();
    let mut about = None;
    let mut grounds: Option<String> = None;
    let mut grounds_file: Option<String> = None;
    let mut evidence_file: Option<String> = None;
    let mut respondent = "commander".to_string();
    let mut i = 0;
    while i < tail.len() {
        if tail[i] != "--option"
            && tail[i] != "--about"
            && tail[i] != "--grounds"
            && tail[i] != "--grounds-file"
            && tail[i] != "--evidence-file"
            && tail[i] != "--image"
            && tail[i] != "--image-file"
            && tail[i] != "--respondent"
        {
            return Err(format!("Unknown ask argument: {}", tail[i]).into());
        }
        if i + 1 >= tail.len() {
            return Err(format!("{} requires a value", tail[i]).into());
        }
        match tail[i] {
            "--option" => options.push(tail[i + 1].to_string()),
            "--about" => {
                if about.is_some() {
                    return Err("Give --about only once".into());
                }
                about = Some(match tail[i + 1].split_once(':') {
                    Some(("wiki", id)) if !id.is_empty() => types::QuestionSubject::Wiki(id.into()),
                    Some(("thread", id)) if !id.is_empty() => {
                        types::QuestionSubject::Thread(id.into())
                    }
                    _ => {
                        return Err(
                            "Use --about wiki:PUBLICATION_ID or --about thread:THREAD_ID".into(),
                        );
                    }
                });
            }
            "--grounds" => grounds = Some(tail[i + 1].to_string()),
            "--grounds-file" => grounds_file = Some(tail[i + 1].to_string()),
            "--evidence-file" => evidence_file = Some(tail[i + 1].to_string()),
            "--image" => images.push(tail[i + 1].to_string()),
            "--image-file" => image_files.push(tail[i + 1].to_string()),
            "--respondent" => respondent = tail[i + 1].to_string(),
            _ => unreachable!(),
        }
        i += 2;
    }
    if options.len() > 8 {
        return Err(
            "Keep a question to at most eight alternatives; written answers are always available"
                .into(),
        );
    }
    if grounds.is_some() && grounds_file.is_some() {
        return Err("Pass either --grounds or --grounds-file, not both".into());
    }
    let grounds_text = match (&grounds, &grounds_file) {
        (Some(text), None) => Some(text.clone()),
        (None, Some(path)) => Some(
            std::fs::read_to_string(path)
                .map_err(|e| format!("Cannot read --grounds-file {path}: {e}"))?,
        ),
        _ => None,
    };
    let evidence_text = match &evidence_file {
        Some(path) => Some(
            std::fs::read_to_string(path)
                .map_err(|e| format!("Cannot read --evidence-file {path}: {e}"))?,
        ),
        None => None,
    };
    if let Some(text) = &evidence_text
        && text.len() > 262144
    {
        return Err("Question evidence page must contain at most 262144 bytes; split it into Markdown grounds and images instead".into());
    }
    send(
        thread,
        body,
        &respondent,
        &options,
        about,
        grounds_text.as_deref(),
        evidence_text.as_deref(),
        (&images, &image_files),
    )
}

fn send(
    thread: &str,
    body: &str,
    respondent: &str,
    options: &[String],
    about: Option<types::QuestionSubject>,
    grounds: Option<&str>,
    evidence_html: Option<&str>,
    (images, image_files): (&[String], &[String]),
) -> Result<()> {
    crate::journal::store::validate_key(thread)?;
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
        let mut command = serde_json::json!({"operation":"question", "thread":thread, "basis": basis, "body":body, "options":options, "respondent":respondent, "affects":[], "supersedes":supersedes});
        if let Some(subject) = &about {
            command["about"] = serde_json::to_value(subject)?;
        }
        if let Some(grounds) = grounds {
            command["grounds"] = serde_json::json!(grounds);
        }
        if let Some(evidence_html) = evidence_html {
            command["evidence_html"] = serde_json::json!(evidence_html);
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
