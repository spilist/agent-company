mod authority;
mod client;
mod conversation;
mod credentials;
mod delivery;
mod describe;
mod files;
mod generated;
mod images;
mod lifecycle;
mod operations;
mod provider_generated;
mod server;
mod store;
mod threads;
mod types;
mod wiki;

use std::{
    fs,
    io::Write,
    path::Path,
    time::{Duration, Instant},
};
pub use store::show;
pub use types::{Command, Request};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "usage: ac workspace serve STORE ASSETS ADDRESS ORIGIN
       ac workspace rules
       ac workspace describe [OPERATION...]
       ac workspace key STORE [SESSION]
       ac workspace apply ENDPOINT CREDENTIAL_FILE REQUEST.json
       ac workspace show ENDPOINT CREDENTIAL_FILE
       ac workspace inbox ENDPOINT CREDENTIAL_FILE SESSION [WAIT_SECONDS]
       ac workspace image ENDPOINT CREDENTIAL_FILE DIGEST NEW_FILE
       ac workspace delivery --help
       ac workspace admin-apply STORE REQUEST.json
       ac workspace admin-show STORE

Serve under /agent-company on loopback ADDRESS behind a tailnet-only proxy.
ENDPOINT includes /agent-company; ORIGIN is the exact browser origin.
Optional AC_FILES_CONFIG names owner-supplied JSON with host and roots [{id,label,path}].
Absent configuration exposes no files; changing exposures requires a restart.
Ordinary apply sends key and command over HTTP; the credential determines the actor.
Actor fields are rejected. Redirects and direct database fallback are disabled.
Retry identical keys and input after an uncertain response.
describe lists wire operation names or their generated fields and value guidance.
It is read-only, requires no credentials or checkout, and grants no authority.

key is explicit filesystem-owner credential bootstrap. SESSION must be registered.
Keep credentials in private files, not URLs or request documents.
admin-apply is trusted local administration with key, actor and command.
It refuses while the controller or another administrative writer owns the store.
Administration is not authenticated delegated workflow evidence.
admin-show is a read-only local snapshot.

inbox filters the shared snapshot to a registered session's assignments.
WAIT_SECONDS (0..60) waits for ready work or unacknowledged input from another actor.
Reading or acknowledging an inbox does not wake a provider or incorporate a message.
Exit status: 0 success, 2 rejected input, unavailable service or uncertain outcome.";

/// Trusted filesystem-owner administration; never used by ordinary HTTP clients.
pub fn apply(root: &Path, request: &Request) -> Result<serde_json::Value> {
    let _writer = crate::storage::writer_lock(root)?;
    store::apply(root, request, "local_administration")
}
fn print(value: &serde_json::Value) -> Result<()> {
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::to_string_pretty(value)?
    )
    .map_err(|_| {
        "Receipt delivery failed; retry the identical request before taking another action".into()
    })
}
pub fn run(args: &[String]) -> Result<()> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"] => println!("{HELP}"),
        ["serve", root, assets, address, origin] => {
            server::serve(Path::new(root), Path::new(assets), address, origin)?
        }
        ["rules"] => print!(
            "{}\n{}\n{}\n{}",
            generated::RULES,
            wiki::RULES,
            delivery::RULES,
            files::RULES
        ),
        ["describe", names @ ..] => print(&describe::describe(names)?)?,
        ["delivery", tail @ ..] => delivery::run(tail)?,
        ["image", endpoint, credential, id, output] => {
            client::image(endpoint, Path::new(credential), id, Path::new(output))?;
            println!("Saved verified image to {output}");
        }

        ["key", root, tail @ ..] if tail.len() <= 1 => println!(
            "{}",
            credentials::key(Path::new(root), tail.first().copied())?
        ),
        ["apply", endpoint, credential, file] => {
            let request: types::ClientRequest = serde_json::from_slice(&fs::read(file)?)?;
            print(&client::call(
                endpoint,
                Path::new(credential),
                "commands",
                Some(&request),
            )?)?;
        }
        ["show", endpoint, credential] => print(&client::call(
            endpoint,
            Path::new(credential),
            "state",
            None,
        )?)?,
        ["admin-apply", root, file] => print(&apply(
            Path::new(root),
            &serde_json::from_slice(&fs::read(file)?)?,
        )?)?,
        ["admin-show", root] => print(&serde_json::to_value(show(Path::new(root), None)?)?)?,
        ["inbox", endpoint, credential, session, tail @ ..] if tail.len() <= 1 => {
            crate::journal::store::validate_key(session)?;
            let wait: u64 = tail.first().map_or(Ok(0), |s| s.parse())?;
            if wait > 60 {
                return Err("Wait must be between 0 and 60 seconds".into());
            }
            let start = Instant::now();
            loop {
                let view = client::call(
                    endpoint,
                    Path::new(credential),
                    &format!("state?session={session}"),
                    None,
                )?;
                let pending = view["journal"]["tasks"]
                    .as_array()
                    .is_some_and(|tasks| tasks.iter().any(|t| t["state"]["phase"] == "ready"))
                    || view["comments"].as_array().is_some_and(|comments| {
                        comments.iter().any(|c| {
                            c["actor"] != *session
                                && c["acknowledged_by"]
                                    .as_array()
                                    .is_some_and(|ids| !ids.iter().any(|id| id == session))
                        })
                    });
                if pending || start.elapsed() >= Duration::from_secs(wait) {
                    print(&view)?;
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
