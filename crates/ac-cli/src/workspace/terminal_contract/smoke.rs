use super::types::{CheckError, ContractResult, Failure, options};
use super::{config, http, verify};
use serde_json::{Value, json};

pub(super) const SMOKE_HELP: &str = "usage: ac workspace terminal-smoke ENDPOINT [--settings FILE] [--overlord-config FILE] [--allow-http] [--peer-map HOST=URL]...

Runs the read-only terminal contract, then creates one temporary window on the local
Overlord, observes real pane output and sends a key that writes a file only in a
temporary directory. The temporary shell exits afterwards. Watch never runs it.";
use std::{fs, io::Write, path::Path, time::Duration};
use ureq::Agent;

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

fn post(url: &str, body: Value, stage: &str) -> ContractResult<Value> {
    let response = agent(Duration::from_secs(2))
        .post(url)
        .header("X-Overlord", "ac")
        .send_json(body)
        .map_err(|_| failure(Failure::Unknown, format!("{stage}: no answer")))?;
    http::json(response, stage)
}

fn get(url: &str, stage: &str) -> ContractResult<Value> {
    let response = agent(Duration::from_secs(2))
        .get(url)
        .header("X-Overlord", "ac")
        .call()
        .map_err(|_| failure(Failure::Unknown, format!("{stage}: no answer")))?;
    http::json(response, stage)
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

fn send(base: &str, pane: &str, id: &str, text: &str, stage: &str) -> ContractResult<()> {
    let reply = post(
        &format!("{base}/api/keys"),
        json!({"pane": pane, "id": id, "text": text, "submit": true}),
        stage,
    )?;
    if reply["ok"] != true {
        return Err(failure(Failure::Unknown, "terminal input not acknowledged"));
    }
    Ok(())
}

struct TemporaryWindow<'a> {
    contract: &'a config::Contract,
    pane: &'a str,
    cwd: &'a Path,
    nonce: &'a str,
}

impl TemporaryWindow<'_> {
    fn present(&self) -> ContractResult<bool> {
        let stage = "temporary window session list";
        let list = http::local_sessions(
            &self.contract.local_base,
            &self.contract.local_host,
            stage,
            http::Deadline::after(Duration::from_secs(2)),
        )?;
        let mut found = false;
        for row in list["sessions"]
            .as_array()
            .ok_or_else(|| failure(Failure::Unknown, stage))?
        {
            let pane = row["pane"]
                .as_str()
                .filter(|id| pane_id(id))
                .ok_or_else(|| failure(Failure::Unknown, stage))?;
            if pane == self.pane {
                if found
                    || row["agent"] != "shell"
                    || row["cwd"].as_str().map(Path::new) != Some(self.cwd)
                {
                    return Err(failure(
                        Failure::Unknown,
                        "temporary window identity uncertain",
                    ));
                }
                found = true;
            }
        }
        Ok(found)
    }

    fn submit(&self, action: &str, text: &str) -> ContractResult<()> {
        if !self.present()? {
            return Err(failure(
                Failure::Unknown,
                "temporary window no longer present",
            ));
        }
        send(
            &self.contract.local_base,
            self.pane,
            &format!("ac-smoke-{action}-{}", self.nonce),
            text,
            &format!("terminal {action}"),
        )
    }

    fn finish(&self) -> ContractResult<()> {
        self.submit("exit", "exit")?;
        wait_for(std::time::Instant::now() + Duration::from_secs(2), || {
            self.present().map(|present| !present)
        })
    }

    fn probe(&self, deadline: std::time::Instant) -> ContractResult<()> {
        let output_marker = format!("ac-smoke-output-{}", self.nonce);
        let (first, second) = output_marker.split_at(11);
        self.submit("output", &format!("printf '{first}'; printf '{second}'"))?;
        let screen_url = format!(
            "{}/api/screen?pane=%25{}&lines=60",
            self.contract.local_base,
            &self.pane[1..]
        );
        wait_for(deadline, || {
            let screen = get(&screen_url, "terminal output probe")?;
            Ok(screen["text"]
                .as_str()
                .is_some_and(|text| text.contains(&output_marker)))
        })?;
        let input_marker = format!("ac-key-arrived-{}", self.nonce);
        let arrived = self.cwd.join("arrived");
        self.submit(
            "input",
            &format!(
                "printf '{input_marker}' > '{}'",
                arrived.display().to_string().replace('\'', "'\\''")
            ),
        )?;
        wait_for(deadline, || {
            Ok(fs::read_to_string(&arrived).is_ok_and(|text| text == input_marker))
        })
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
    let window = TemporaryWindow {
        contract,
        pane: &pane,
        cwd: &cwd,
        nonce: &nonce,
    };
    wait_for(deadline, || window.present())
        .map_err(|_| failure(Failure::Unknown, "created window ownership not confirmed"))?;
    let probe = window.probe(deadline);
    window
        .finish()
        .map_err(|_| failure(Failure::Unknown, "temporary window cleanup not confirmed"))?;
    probe?;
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
