use super::types::{CheckError, ContractResult, Failure, options};
use super::{config, verify};
use serde_json::{Value, json};

pub(super) const SMOKE_HELP: &str = "usage: ac workspace terminal-smoke ENDPOINT [--settings FILE] [--overlord-config FILE] [--allow-http] [--peer-map HOST=URL]...

Runs the read-only terminal contract, then creates one temporary window on the local
Overlord, observes real pane output and sends a key that writes a file only in a
temporary directory. The temporary shell exits afterwards. Watch never runs it.";
use std::{fs, io::Write, path::Path, time::Duration};
use ureq::{Agent, Body, http::Response};

fn failure(failure: Failure, stage: impl Into<String>) -> CheckError {
    CheckError::new(failure, stage)
}

fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn response_json(response: &mut Response<Body>, stage: &str) -> ContractResult<Value> {
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let kind = if status >= 500 || matches!(status, 408 | 429) {
            Failure::Unknown
        } else {
            Failure::Mismatch
        };
        return Err(failure(kind, format!("{stage}: HTTP {status}")));
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| failure(Failure::Unknown, format!("{stage}: body was not read")))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| failure(Failure::Mismatch, format!("{stage}: invalid JSON")))
}

fn post(url: &str, body: Value, stage: &str) -> ContractResult<Value> {
    let mut response = agent(Duration::from_secs(2))
        .post(url)
        .header("X-Overlord", "ac")
        .send_json(body)
        .map_err(|_| failure(Failure::Unknown, format!("{stage}: no answer")))?;
    response_json(&mut response, stage)
}

fn get(url: &str, stage: &str) -> ContractResult<Value> {
    let mut response = agent(Duration::from_secs(2))
        .get(url)
        .header("X-Overlord", "ac")
        .call()
        .map_err(|_| failure(Failure::Unknown, format!("{stage}: no answer")))?;
    response_json(&mut response, stage)
}

fn pane_id(pane: &str) -> bool {
    pane.strip_prefix('%')
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

fn wait_for(
    deadline: std::time::Instant,
    mut check: impl FnMut() -> ContractResult<bool>,
) -> ContractResult<()> {
    loop {
        if check()? {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(failure(Failure::Unknown, "terminal smoke timed out"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn pane_is_temporary(base: &str, pane: &str, cwd: &Path) -> ContractResult<bool> {
    let sessions = get(
        &format!("{base}/api/sessions?read_only=1"),
        "temporary window session list",
    )?;
    let found = sessions["sessions"].as_array().is_some_and(|sessions| {
        sessions.iter().any(|session| {
            session["pane"] == pane
                && session["agent"] == "shell"
                && session["cwd"]
                    .as_str()
                    .is_some_and(|listed| Path::new(listed) == cwd)
        })
    });
    Ok(found)
}

fn send(base: &str, pane: &str, id: &str, text: &str, stage: &str) -> ContractResult<()> {
    post(
        &format!("{base}/api/keys"),
        json!({"pane": pane, "id": id, "text": text, "submit": true}),
        stage,
    )?;
    Ok(())
}

struct TemporaryWindow<'a> {
    base: &'a str,
    pane: &'a str,
    nonce: &'a str,
}

impl Drop for TemporaryWindow<'_> {
    fn drop(&mut self) {
        let _ = send(
            self.base,
            self.pane,
            &format!("ac-smoke-exit-{}", self.nonce),
            "exit",
            "temporary window cleanup",
        );
    }
}

pub(super) fn run_contract(contract: &super::config::Contract) -> ContractResult<String> {
    let temp = tempfile::tempdir()
        .map_err(|error| failure(Failure::Unknown, format!("temporary directory: {error}")))?;
    let cwd = fs::canonicalize(temp.path())
        .map_err(|error| failure(Failure::Unknown, format!("temporary directory: {error}")))?;
    let nonce = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| failure(Failure::Unknown, error.to_string()))?
            .as_nanos()
    );
    let request = format!("ac-smoke-{nonce}");
    let pane = post(
        &format!("{}/api/terminal-create", contract.local_base),
        json!({"request_id": request, "kind": "window", "target": Value::Null, "cwd": cwd}),
        "temporary window creation",
    )?;
    let pane = pane["pane"]
        .as_str()
        .filter(|pane| pane_id(pane))
        .ok_or_else(|| failure(Failure::Mismatch, "temporary window creation named no pane"))?
        .to_owned();
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    wait_for(deadline, || {
        pane_is_temporary(&contract.local_base, &pane, &cwd)
    })?;
    let _temporary = TemporaryWindow {
        base: &contract.local_base,
        pane: &pane,
        nonce: &nonce,
    };

    let output_marker = format!("ac-smoke-output-{nonce}");
    let (first, second) = output_marker.split_at(11);
    send(
        &contract.local_base,
        &pane,
        &format!("ac-smoke-output-{nonce}"),
        &format!("printf '{first}'; printf '{second}'"),
        "terminal output probe",
    )?;
    let screen_url = format!(
        "{}/api/screen?pane=%25{}&lines=60",
        contract.local_base,
        &pane[1..]
    );
    wait_for(deadline, || {
        let screen = get(&screen_url, "terminal output probe")?;
        Ok(screen["text"]
            .as_str()
            .is_some_and(|text| text.contains(&output_marker)))
    })?;

    let input_marker = format!("ac-key-arrived-{nonce}");
    let arrived = cwd.join("arrived");
    send(
        &contract.local_base,
        &pane,
        &format!("ac-smoke-input-{nonce}"),
        &format!("printf '{input_marker}' > '{}'", arrived.display()),
        "terminal input probe",
    )?;
    wait_for(deadline, || {
        Ok(fs::read_to_string(&arrived).is_ok_and(|text| text == input_marker))
    })?;
    let mut summary = format!(
        "real terminal smoke passed on {} ({pane})",
        contract.local_host
    );
    if let Some(url) = contract.urls.get(&contract.local_host) {
        summary.push_str(&format!(" via {url}"));
    }
    Ok(summary)
}

fn fail(error: CheckError) -> ! {
    println!("{} — {}", error.stage, error.failure.reason());
    let _ = std::io::stdout().flush();
    std::process::exit(error.failure.code())
}

pub fn run(args: &[&str]) -> super::super::Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        println!("{SMOKE_HELP}");
        return Ok(());
    }
    let parsed = options(args)?;
    let settings = config::read_required(&parsed.settings).unwrap_or_else(|e| fail(e));
    let overlord = config::read_optional(&parsed.overlord_config).unwrap_or_else(|e| fail(e));
    if !config::enabled(&settings, &overlord) {
        println!("terminals are not enabled on this machine; smoke not needed");
        return Ok(());
    }
    if let Err(error) = verify::check(&parsed) {
        fail(error);
    }
    let contract = config::load(
        &parsed.endpoint,
        &settings,
        &overlord,
        parsed.allow_http,
        &parsed.peer_map,
    )
    .unwrap_or_else(|e| fail(e));
    match run_contract(&contract) {
        Ok(summary) => {
            println!("{summary}");
            Ok(())
        }
        Err(error) => fail(error),
    }
}
