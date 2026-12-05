mod generated;
mod operations;
mod server;
mod store;
mod types;
mod wiki;

use std::{
    fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};
pub use store::{apply, show};
pub use types::{Command, Request};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "usage: ac workspace serve STORE ASSETS ADDRESS ORIGIN
       ac workspace rules
       ac workspace key STORE
       ac workspace apply STORE REQUEST.json
       ac workspace show STORE
       ac workspace inbox STORE SESSION [WAIT_SECONDS]

Serve the SvelteKit workspace under /agent-company on a loopback ADDRESS.
ORIGIN is the exact browser origin, for example https://host.tailnet.ts.net.
Use a tailnet-only reverse proxy that preserves the /agent-company path.
ASSETS is the built SvelteKit directory (web/dist/workspace).
key prints the private commander access key; enter it in the browser connection form.
Do not send it in URLs or share it with a worker. The server never prints it.

Local apply trusts the filesystem owner. REQUEST contains key, actor and command.
Use actor controller only to register a Codex or Claude provider session.
Use actor commander for human-originated intake, assignment and assessments.
Workers use their registered session ID for take, report, wait and acknowledge.
Read the Workspace Contract beside the implementation for payloads and recovery.

inbox is a read-only projection of assigned work and comments, not a pickup receipt.
WAIT_SECONDS (0..60) waits for ready work or unacknowledged commander comments.
The running CLI agent explicitly takes work and reports evidence through apply.
This interface does not launch a model, inject terminal keys or wake an idle agent.
Retry identical request keys after lost receipts; changed input needs a new key.
Exit status: 0 success, 2 rejected input or unavailable operation.";

pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"] => println!("{HELP}"),
        ["serve", root, assets, address, origin] => {
            server::serve(Path::new(root), Path::new(assets), address, origin)?
        }
        ["rules"] => print!("{}\n{}", generated::RULES, wiki::RULES),
        ["key", root] => println!("{}", server::key(Path::new(root))?),
        ["apply", root, file] => {
            let request = serde_json::from_slice(&fs::read(file)?)?;
            let receipt = apply(Path::new(root), &request)?;
            writeln!(
                std::io::stdout().lock(),
                "{}",
                serde_json::to_string_pretty(&receipt)?
            )
            .map_err(|e| {
                format!("Committed but receipt delivery failed ({e}); retry the identical request.")
            })?;
        }
        ["show", root] => println!(
            "{}",
            serde_json::to_string_pretty(&show(Path::new(root), None)?)?
        ),
        ["inbox", root, session, tail @ ..] if tail.len() <= 1 => {
            let wait: u64 = tail.first().map_or(Ok(0), |s| s.parse())?;
            if wait > 60 {
                return Err("Wait must be between 0 and 60 seconds".into());
            }
            let start = Instant::now();
            loop {
                let view = show(Path::new(root), Some(session))?;
                let pending = view
                    .journal
                    .tasks
                    .iter()
                    .any(|t| t.state.phase == crate::journal::generated::Phase::Ready)
                    || view.comments.iter().any(|c| {
                        c.actor == "commander" && !c.acknowledged_by.iter().any(|id| id == session)
                    });
                if pending || start.elapsed() >= Duration::from_secs(wait) {
                    println!("{}", serde_json::to_string_pretty(&view)?);
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests;
