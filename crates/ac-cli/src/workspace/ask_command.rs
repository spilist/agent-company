use super::*;
use std::path::Path;

fn context(endpoint: &str, credential: &Path, thread: &str) -> Result<serde_json::Value> {
    client::call(
        endpoint,
        credential,
        &format!("question-context?thread={thread}"),
        None,
    )
}

fn ask_view(
    endpoint: &str,
    credential: &Path,
    thread: &str,
) -> Result<(serde_json::Value, Option<String>)> {
    let mut view = context(endpoint, credential, thread)?;
    let supersede = match view["state"].as_str() {
        Some("stale") => view["id"].as_str().map(str::to_owned),
        _ => None,
    };
    Ok((view["basis"].take(), supersede))
}

fn question_stale(endpoint: &str, credential: &Path, thread: &str, id: &str) -> bool {
    context(endpoint, credential, thread).is_ok_and(|v| v["id"] == id && v["state"] == "stale")
}

pub(super) fn prepare(
    endpoint: &str,
    credential: &Path,
    thread: &str,
    options: &[String],
) -> Result<Option<String>> {
    let response = client::json_call_timed(
        endpoint,
        credential,
        "rule-changes",
        Some(&serde_json::json!({"thread": thread, "options": options})),
        420,
    )?;
    Ok(response["rule_changes"].as_str().map(str::to_owned))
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
        (thread, &respondent),
        body,
        &options,
        about,
        Evidence {
            grounds: grounds_text.as_deref(),
            evidence_html: evidence_text.as_deref(),
            images: &images,
            image_files: &image_files,
        },
    )
}

struct Evidence<'a> {
    grounds: Option<&'a str>,
    evidence_html: Option<&'a str>,
    images: &'a [String],
    image_files: &'a [String],
}

fn send(
    (thread, respondent): (&str, &str),
    body: &str,
    options: &[String],
    about: Option<types::QuestionSubject>,
    Evidence {
        grounds,
        evidence_html,
        images,
        image_files,
    }: Evidence<'_>,
) -> Result<()> {
    crate::journal::store::validate_key(thread)?;
    let (endpoint, credential) = reply_config::read(thread)?;
    if super::rule_decision::has_install_option(options) {
        prepare(&endpoint, Path::new(&credential), thread, options)?;
    }
    let mut image_ids: Vec<String> = Vec::new();
    for id in images {
        image_ids.push(id.clone());
    }
    for path in image_files {
        image_ids.push(client::upload_image(
            &endpoint,
            Path::new(&credential),
            path,
        )?);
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

pub(super) fn rule_changes(
    endpoint: &str,
    credential: &str,
    thread: &str,
    tail: &[&str],
) -> super::Result<()> {
    crate::journal::store::validate_key(thread)?;
    let (pairs, rest) = tail.as_chunks::<2>();
    if !rest.is_empty() || pairs.iter().any(|pair| pair[0] != "--option") {
        return Err("usage: ac workspace rule-changes ENDPOINT CREDENTIAL_FILE THREAD --option TEXT [--option TEXT]...".into());
    }
    let options = pairs
        .iter()
        .map(|pair| pair[1].to_owned())
        .collect::<Vec<_>>();
    let response = prepare(endpoint, std::path::Path::new(credential), thread, &options)?;
    super::print(&serde_json::json!({"rule_changes": response}))
}
