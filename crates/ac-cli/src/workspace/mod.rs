mod amendments;
mod authority;
mod board;
mod brief;
mod client;
mod conversation;
mod credentials;
mod delivery;
mod describe;
mod drafts;
mod duty;
mod generated;

pub(crate) fn return_rules(db: &rusqlite::Connection) -> Result<()> {
    use rusqlite::functions::FunctionFlags;
    db.create_scalar_function(
        "recover_worker_route",
        4,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |c| {
            Ok(generated::recover_worker_route(
                c.get(0)?,
                c.get(1)?,
                c.get(2)?,
                c.get(3)?,
            ))
        },
    )?;
    Ok(())
}
mod idle_offer;
mod images;
mod landing;
mod lifecycle;
mod links;
pub mod look;
mod operations;
mod owed;
mod partition;
mod promise_generated;
mod promise_outcomes;
mod promises;
mod provider;
mod push;
mod readings;
mod reply_config;
mod repositories;
mod retro;
mod schedule;
mod server;
mod settings;
mod source_inventory;
mod stats;
mod store;
mod threads;
#[cfg(unix)]
mod types;
mod upgrade;
mod watch;
mod wiki;
mod wip;
mod work_sources;
pub mod worker;

#[test]
fn every_translated_rule_matches_its_lean_definition_on_every_sample() {
    crate::test_lean::compare(
        "journal",
        &[
            ("journal", crate::journal::generated::rule),
            ("origin", source_inventory::generated::rule),
            ("board", board::generated::rule),
            ("delivery", delivery::generated::rule),
            ("wiki", wiki::generated::rule),
            ("worker", worker::generated::rule),
            ("landing", landing::generated::rule),
            ("rotation", worker::rotation_generated::rule),
            ("workspace", generated::rule),
            ("promise", promise_generated::rule),
            ("compose", drafts::generated::rule),
            ("repository", repositories::generated::rule),
        ],
    );
}

#[cfg(test)]
pub(crate) use delivery::NOTICE as DELIVERY_NOTICE;
pub(crate) use delivery::ask as ask_hook;
pub(crate) use delivery::mentions as delivery_mentions;
pub(crate) use source_inventory::{attribute_all, generated as origin};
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
       ac workspace apply ENDPOINT CREDENTIAL_FILE REQUEST.json [ACTING_CREDENTIAL_FILE]
       ac workspace reply THREAD TEXT
       ac workspace ask THREAD TEXT
       ac workspace resolve THREAD COMMENT DIGEST REASON
       ac workspace show ENDPOINT CREDENTIAL_FILE
       ac workspace look ENDPOINT CREDENTIAL_FILE
       ac workspace inbox ENDPOINT CREDENTIAL_FILE SESSION [WAIT_SECONDS]
       ac workspace image ENDPOINT CREDENTIAL_FILE DIGEST NEW_FILE
       ac workspace watch --help
       ac workspace init --help
       ac workspace upgrade --help
       ac workspace look --help
       ac workspace admin-apply STORE REQUEST.json
       ac workspace admin-show STORE
       ac workspace source-inventory STORE [grants|commissions:ROWID]
       ac workspace source-digest STORE SESSION EVENT SNAPSHOT
       ac workspace source-observation ENDPOINT CREDENTIAL_FILE ID

Serve under /agent-company on loopback ADDRESS behind a tailnet-only proxy.
ENDPOINT includes /agent-company; ORIGIN is the exact browser origin.
reply, ask and resolve use the controller's current per-thread route, or the environment variables
AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL when both are set.
ask creates the same level-0 decision that a question record creates, in one line like reply; it reads the basis first, defaults to the commander with no options, and needs the question authority (manage) a plain reply does not.
Set AC_REPLY_KEY to the printed request key to retry an uncertain reply or ask with the same text.
Ordinary apply sends key and command over HTTP; the credential determines the actor.
Actor fields are rejected. Redirects and direct database fallback are disabled.
A request made with the administration key names `acting` and adds that session's credential file.
Retry identical keys and input after an uncertain response.
show and inbox list standing conditions under `conditions`: current levels reported by checks.
Level unknown with stale true means the reporter went quiet; a condition is not an instruction.
A condition's `occurrence` is open while it needs attention or stays unknown, and `waiting` says
no owner was told. `occurrences` counts those begun in the last seven days and where each was told.
describe lists wire operation names or their generated fields and value guidance.
It is read-only, requires no credentials or checkout, and grants no authority.

key is explicit filesystem-owner credential bootstrap. SESSION must be registered.
Keep credentials in private files, not URLs or request documents.
admin-apply is trusted local administration with key, actor and command.
It refuses while the controller or another administrative writer owns the store.
Administration is not authenticated delegated workflow evidence.
admin-show is a read-only local snapshot.
source-inventory pages local grant and commission source references for migration preflight.
Its observations do not establish human origin, current authority or a complete concurrent scan.
source-digest validates a preserved event and computes the attestation content digest.
source-observation retrieves a retained attestation for the authenticated commander.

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
        ["hook-capabilities"] => println!("workspace-reply-resolve-v1"),
        ["rules"] => print!(
            "{}\n{}\n{}\n{}\n{}\n{}",
            generated::RULES,
            wiki::RULES,
            delivery::RULES,
            drafts::generated::RULES,
            duty::generated::RULES,
            schedule::generated::RULES
        ),
        ["describe", names @ ..] => print(&describe::describe(names)?)?,
        ["watch", tail @ ..] => watch::run(tail)?,
        ["init", tail @ ..] => settings::run(tail)?,
        ["upgrade", "--help" | "-h"] => println!("{}", upgrade::HELP),
        ["upgrade", tail @ ..] => upgrade::run(tail)?,
        ["look", "--help" | "-h"] => println!("{}", look::HELP),
        ["look", first, second] if Path::new(first).is_dir() => look::run(&[first, second])?,
        ["look", store] => look::run(&[store])?,
        ["landing-github-provider"] => landing::github_provider::run()?,
        ["landing-install-job", store, checkout, commit] => landing::installer::fenced_job(
            Path::new(store),
            Path::new(checkout),
            commit,
            Path::new("make"),
        )?,
        ["landing-install-start", store, report, checkout, commit] => {
            let unit = landing::installer::launch(
                Path::new(store),
                report,
                Path::new(checkout),
                commit,
                &std::env::current_exe()?,
                Path::new("systemd-run"),
            )?;
            println!("{unit}");
        }
        ["landing-install-status", store] => print(&landing::installer::status(
            Path::new(store),
            Path::new("systemctl"),
        )?)?,
        #[cfg(unix)]
        ["image", endpoint, credential, id, output] => {
            client::image(endpoint, Path::new(credential), id, Path::new(output))?;
            println!("Saved verified image to {output}");
        }

        ["key", root, tail @ ..] if tail.len() <= 1 => println!(
            "{}",
            credentials::key(Path::new(root), tail.first().copied())?
        ),
        ["apply", endpoint, credential, file, acting @ ..] if acting.len() <= 1 => {
            let request: types::ClientRequest = serde_json::from_slice(&fs::read(file)?)?;
            let request = serde_json::to_value(request)?;
            print(&client::acting_call(
                endpoint,
                Path::new(credential),
                acting.first().map(Path::new),
                "commands",
                Some(&request),
            )?)?;
        }
        ["reply", thread, body] | ["ask", thread, body] | ["resolve", thread, _, _, body] => {
            crate::journal::store::validate_key(thread)?;
            let (endpoint, credential) = reply_config::read(thread)?;
            let key = match std::env::var("AC_REPLY_KEY") {
                Ok(key) => key,
                Err(std::env::VarError::NotPresent) => {
                    let mut bytes = [0u8; 16];
                    getrandom::fill(&mut bytes).map_err(|_| "Cannot generate reply identity")?;
                    format!(
                        "reply-{}",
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
            let mut command = match args.as_slice() {
                ["reply", _, _] => {
                    serde_json::json!({"operation":"comment", "thread":thread, "body":body})
                }
                ["ask", _, _] => {
                    serde_json::json!({"operation":"question", "thread":thread, "basis": ask_basis()?, "body":body, "options":[], "respondent":"commander", "affects":[], "supersedes":null})
                }
                ["resolve", _, source, digest, _] => {
                    serde_json::json!({"operation":"resolve_reply", "thread":thread, "source":source, "digest":digest, "reason":body})
                }
                _ => unreachable!(),
            };
            let is_ask = matches!(args.as_slice(), ["ask", _, _]);
            let request = serde_json::json!({"key": key, "command": command});
            let mut receipt = client::json_call(
                &endpoint,
                Path::new(&credential),
                "commands",
                Some(&request),
            );
            if is_ask && let Err(error) = &receipt {
                // `question.id == request.key`, so confirmation is by key; the
                // thread and body must also match, so reusing the key for
                // different text never reports the earlier ask as success.
                let ask_landed = || -> bool {
                    client::call(&endpoint, Path::new(&credential), "state", None)
                        .ok()
                        .and_then(|view| {
                            view["questions"].as_array().and_then(|questions| {
                                questions
                                    .iter()
                                    .find(|q| {
                                        q["id"] == key
                                            && q["thread"] == *thread
                                            && q["body"] == *body
                                    })
                                    .map(|q| q["id"].clone())
                            })
                        })
                        .is_some()
                };
                if error
                    .to_string()
                    .contains("already identifies different input")
                    && ask_landed()
                {
                    // The ask landed under this key, but its basis has since
                    // moved, so an identical retry would be different bytes.
                    // The original ask is confirmed from the board instead of
                    // duplicating it.
                    print(
                        &serde_json::json!({"key": key, "operation": "question", "thread": thread, "question": key}),
                    )?;
                    return Ok(());
                }
                if error.to_string().to_ascii_lowercase().contains("basis") {
                    command = serde_json::json!({"operation":"question", "thread":thread, "basis": ask_basis()?, "body":body, "options":[], "respondent":"commander", "affects":[], "supersedes":null});
                    let retry = serde_json::json!({"key": key, "command": command});
                    receipt = client::json_call(
                        &endpoint,
                        Path::new(&credential),
                        "commands",
                        Some(&retry),
                    );
                    if let Err(retry_error) = &receipt
                        && retry_error
                            .to_string()
                            .contains("already identifies different input")
                        && ask_landed()
                    {
                        print(
                            &serde_json::json!({"key": key, "operation": "question", "thread": thread, "question": key}),
                        )?;
                        return Ok(());
                    }
                }
            }
            let receipt = receipt.map_err(|error| {
                format!("{error}; retry the same thread and text with AC_REPLY_KEY={key}")
            })?;
            print(&receipt).map_err(|error| {
                format!("{error}; retry the same thread and text with AC_REPLY_KEY={key}")
            })?;
        }
        ["show", endpoint, credential] => print(&client::call(
            endpoint,
            Path::new(credential),
            "state",
            None,
        )?)?,
        ["look", endpoint, credential] => {
            let view = client::call(endpoint, Path::new(credential), "state", None)?;
            let offer = &view["idle_offer"];
            let slots = crate::slots::list().ok();
            let free = slots
                .as_ref()
                .and_then(|s| s["slots"].as_array())
                .map(|slots| slots.iter().filter(|s| s["owner"].is_null()).count());
            let mut lines = vec![format!(
                "situation board observed_at {}",
                offer["observed_at"].as_str().unwrap_or("기록 없음")
            )];
            match free {
                Some(count) => {
                    lines.push(format!("empty slots {count} (ac slot list, this machine)"))
                }
                None => lines.push("empty slots 기록 없음 (ac slot list unreadable)".to_owned()),
            }
            let slot_free = free.is_some_and(|count| count > 0);
            let slot_known = free.is_some();
            match offer["goals"].as_array() {
                Some(goals) if !goals.is_empty() => {
                    for goal in goals {
                        let seconds = goal["idle_seconds"]
                            .as_u64()
                            .map_or("기록 없음".to_owned(), |n| format!("{n} seconds"));
                        for candidate in goal["candidates"].as_array().into_iter().flatten() {
                            if slot_known && !slot_free {
                                lines.push(format!(
                                    "candidate {} {} withheld: no empty slot on this machine idle {seconds} since {} goal {}",
                                    candidate["task"].as_str().unwrap_or("?"),
                                    candidate["title"].as_str().unwrap_or(""),
                                    goal["idle_since"].as_str().unwrap_or("기록 없음"),
                                    goal["goal"].as_str().unwrap_or("?"),
                                ));
                            } else {
                                lines.push(format!(
                                    "candidate {} {} idle {seconds} since {} goal {}",
                                    candidate["task"].as_str().unwrap_or("?"),
                                    candidate["title"].as_str().unwrap_or(""),
                                    goal["idle_since"].as_str().unwrap_or("기록 없음"),
                                    goal["goal"].as_str().unwrap_or("?"),
                                ));
                            }
                        }
                    }
                }
                _ => lines.push("candidate 없음".to_owned()),
            }
            match offer["held"].as_array() {
                Some(held) if !held.is_empty() => {
                    for item in held {
                        lines.push(format!(
                            "held {} {} grounds {} by {} resume {}",
                            item["task"].as_str().unwrap_or("?"),
                            item["title"].as_str().unwrap_or(""),
                            item["grounds"].as_str().unwrap_or("기록 없음"),
                            item["by"].as_str().unwrap_or("기록 없음"),
                            item["resume_when"].as_str().unwrap_or("기록 없음"),
                        ));
                    }
                }
                _ => lines.push("held 없음".to_owned()),
            }
            println!("{}", lines.join("\n"));
        }
        ["admin-apply", root, file] => print(&apply(
            Path::new(root),
            &serde_json::from_slice(&fs::read(file)?)?,
        )?)?,
        ["admin-show", root] => print(&serde_json::to_value(show(Path::new(root), None, None)?)?)?,
        ["source-inventory", root, tail @ ..] if tail.len() <= 1 => print(
            &source_inventory::read(Path::new(root), tail.first().copied())?,
        )?,
        ["source-digest", root, session, event, snapshot] => print(
            &source_inventory::source_digest(Path::new(root), session, event, snapshot)?,
        )?,
        ["source-observation", endpoint, credential, id] => {
            crate::journal::store::validate_key(id)?;
            print(&client::call(
                endpoint,
                Path::new(credential),
                &format!("source-observations/{id}"),
                None,
            )?)?
        }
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
mod model_tests;

#[cfg(test)]
mod tests;
