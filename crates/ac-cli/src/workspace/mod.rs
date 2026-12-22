mod amendments;
mod ask_command;
mod authority;
mod board;
mod board_text;
#[cfg(test)]
mod board_text_tests;
mod board_time;
mod brief;
mod client;
mod conversation;
mod credentials;
mod delivery;
mod describe;
mod drafts;
pub(crate) mod duty;
mod evidence;
mod generated;
mod idle_offer;
mod images;
mod issue_watch;
mod landing;
mod lifecycle;
mod links;
pub mod look;
mod mcp;
mod operations;
mod owed;
mod partition;
mod perf;
mod promise_generated;
mod promise_outcomes;
mod promises;
mod provider;
mod push;
mod readings;
mod reply_config;
mod report_commit;
mod report_handoff;
mod repository_rules;
mod work_index;
pub(crate) use repository_rules::return_rules;
mod repositories;
mod retro;
mod schedule;
mod server;
mod settings;
mod settings_write;
mod source_inventory;
mod stats;
mod store;
pub mod tailscale;
mod task_origin;
mod task_sources;
mod task_time;
mod threads;
#[cfg(unix)]
mod types;
mod upgrade;
pub mod vault;
mod verdict_delivery;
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

const HELP: &str = "usage: ac workspace serve STORE ASSETS ADDRESS ORIGIN [--exit-on-stdin-close]
       ac workspace rules
       ac workspace describe [OPERATION...]
       ac workspace key STORE [SESSION]
       ac workspace apply ENDPOINT CREDENTIAL_FILE REQUEST.json [ACTING_CREDENTIAL_FILE]
       ac workspace mcp ENDPOINT SESSION_CREDENTIAL THREAD
       ac workspace mcp-check TARGET TOKEN_FILE THREAD [read|write [SESSION]]
       ac workspace mcp-http ADDRESS TOKEN_FILE ENDPOINT SESSION_CREDENTIAL THREAD read|write
       ac workspace reply [--request] THREAD TEXT
       ac workspace reply --promise THREAD SOURCE UTC_DEADLINE TEXT
       ac workspace reply --to THREAD COMMENT DIGEST TEXT
       ac workspace ask THREAD TEXT [--alongside] [--supersedes QUESTION_ID] [--about wiki:PUBLICATION_ID | --about thread:THREAD_ID | --about issue:https://github.com/OWNER/REPO/issues/NUMBER] [--option TEXT]... [--step TEXT]... [--secret SLUG DESTINATION NAME] [--grounds TEXT | --grounds-file FILE] [--evidence-file FILE] [--image DIGEST]... [--image-file FILE]... [--respondent SESSION]
       ac workspace resolve THREAD COMMENT DIGEST REASON
       ac workspace show ENDPOINT CREDENTIAL_FILE
       ac workspace waits ENDPOINT CREDENTIAL_FILE
       ac workspace task ENDPOINT CREDENTIAL_FILE TASK
       ac workspace look ENDPOINT CREDENTIAL_FILE
       ac workspace inbox ENDPOINT CREDENTIAL_FILE SESSION [WAIT_SECONDS]
       ac workspace upload-image ENDPOINT CREDENTIAL_FILE FILE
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
       ac workspace work-index PAGE (HOLDER | ENGINE PROVIDER_SESSION) < SNAPSHOT
       ac workspace task-sources ENDPOINT CREDENTIAL_FILE TASK
       ac workspace reach ENDPOINT CREDENTIAL_FILE [HOST]

Serve under /agent-company behind a tailnet-only proxy. Use 127.0.0.1:PORT or [::1]:PORT for ADDRESS.
With --exit-on-stdin-close, serve exits 0 when standard input reaches end of file and 2 when it cannot be read, dropping active connections and keeping the store.
ENDPOINT includes /agent-company; ORIGIN is the exact browser origin.
reply --request explicitly asks the bound main for a reply. Use your own session credential.
reply --to answers one peer request by its comment and latest digest from owed_replies.
reply, ask and resolve use the controller's current per-thread route, or the environment variables
AC_WORKSPACE_ENDPOINT and AC_SESSION_CREDENTIAL when both are set.
ask creates the same level-0 decision that a question record creates, in one line like reply; it reads the basis first, defaults to the commander with no options, and needs the question authority (manage) a plain reply does not.
--about links the decision to a published wiki revision, a conversation or a linked ordinary GitHub issue; an issue question records that issue and the controller watches its new or edited comments while the question is current.
--grounds or --grounds-file attaches Markdown grounds, --evidence-file attaches an HTML evidence page read from FILE, and --image or --image-file attaches already uploaded or local images; --alongside keeps existing open questions, --supersedes QUESTION_ID replaces one named open or stale question, and otherwise a new question replaces a non-alongside open question. Main reviews .main_brief.possible_answers in show or inbox and can record a clear choice with recognize_answer (thread, question, current thread basis, comment, digest, choice, list later commander comment IDs in reviewed, include rationale for interpretation or follow-ups). To close a question without an answer, use apply with withdraw_question (thread, question, reason).
Set AC_REPLY_KEY to the printed request key to retry an uncertain reply or ask with the same text.
upload-image stores one PNG, JPEG, GIF or WebP (up to 8 MiB) and prints JSON with its SHA-256 id. Pass it in images on a separate comment. Upload alone leaves the conversation and open question unchanged.
Ordinary apply sends key and command over HTTP; the credential determines the actor.
Actor fields are rejected. Redirects and direct database fallback are disabled.
A request made with the administration key names `acting` and adds that session's credential file.
Retry identical keys and input after an uncertain response.
reach reads every machine in the workspace's Overlord roster at once, for the commander's or the current main's key: whether each answers (or its error), each pane with the registered sessions it runs, whether ac's messages go there (input) and what delivery says of it now (receiver), what an unregistered agent session lacks, and each machine's CLI settings with their check time and its worker loop's last request. It types nothing and exits 2 when the roster is unread or HOST is not in it. Use it before reporting that a machine cannot be reached.
show and inbox list standing conditions under `conditions`: current levels reported by checks.
Level unknown with stale true means the reporter went quiet; a condition is not an instruction.
The text look prints the human level-0 board as a short text: the header gives
the show command once, each summary gives its jq filter, drawn from the same snapshot as the page.
A store directory as the first argument photographs the installed build instead.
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

waits reads the current waiting and uncertain reports in one show snapshot, independently of notice delivery.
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
        ["serve", root, assets, address, origin, owner @ ..]
            if matches!(owner, [] | ["--exit-on-stdin-close"]) =>
        {
            if !owner.is_empty() {
                // The owner holds the writer from spawn. EOF also covers death during startup.
                std::thread::Builder::new().spawn(|| {
                    let read = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
                    if read.is_err() {
                        use std::io::Write;
                        let _ = writeln!(
                            std::io::stderr(),
                            "Could not read the server owner's standard input"
                        );
                        std::process::exit(2);
                    }
                    std::process::exit(0);
                })?;
            }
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
        ["look-serve", parent, ac, store, assets, address, origin] => {
            look::serve(parent, ac, [store, assets, address, origin])?
        }
        ["look", first, second] if Path::new(first).is_dir() => look::run(&[first, second])?,
        ["look", store] => look::run(&[store])?,
        ["landing-github-provider"] => landing::github_provider::run()?,
        ["landing-install-job", store, checkout, commit] => {
            landing::installer::fenced_job(Path::new(store), Path::new(checkout), commit)?
        }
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
        ["upload-image", endpoint, credential, path] => {
            let id = client::upload_image(endpoint, Path::new(credential), path)?;
            print(&serde_json::json!({"id": id}))?;
        }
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
            let request = worker::noted(serde_json::to_value(request)?)?;
            print(&client::acting_call(
                endpoint,
                Path::new(credential),
                acting.first().map(Path::new),
                "commands",
                Some(&request),
            )?)?;
        }
        ["mcp-check", target, token, thread, tail @ ..] => {
            match mcp::http::check::run_args(target, token, thread, tail) {
                Ok(message) => println!("{message}"),
                Err(fault) => {
                    println!("{}", fault.message());
                    std::process::exit(fault.code());
                }
            }
        }
        ["mcp", endpoint, credential, thread] => mcp::run(endpoint, Path::new(credential), thread)?,
        [
            "mcp-http",
            address,
            token,
            endpoint,
            credential,
            thread,
            mode,
        ] => mcp::http::run(
            address,
            Path::new(token),
            endpoint,
            Path::new(credential),
            thread,
            mode,
        )?,
        ["ask", thread, body, tail @ ..] => {
            ask_command::run(thread, body, tail)?;
        }
        ["ask", ..] => {
            return Err(HELP.into());
        }
        ["reply", thread, body]
        | ["reply", "--promise", thread, _, _, body]
        | ["reply", "--request", thread, body]
        | ["reply", "--to", thread, _, _, body]
        | ["resolve", thread, _, _, body] => {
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
            let command = match args.as_slice() {
                ["reply", "--promise", _, source, deadline, _] => {
                    serde_json::json!({"operation":"promise","thread":thread,"source":source,"deadline":deadline,"body":body})
                }
                ["reply", "--request", _, _] => {
                    serde_json::json!({"operation":"comment", "thread":thread, "body":body, "request_reply":true})
                }
                ["reply", "--to", _, source, digest, _] => {
                    serde_json::json!({"operation":"comment", "thread":thread, "body":body, "in_reply_to":source, "reply_digest":digest})
                }
                ["reply", _, _] => {
                    serde_json::json!({"operation":"comment", "thread":thread, "body":body})
                }
                ["resolve", _, source, digest, _] => {
                    serde_json::json!({"operation":"resolve_reply", "thread":thread, "source":source, "digest":digest, "reason":body})
                }
                _ => unreachable!(),
            };
            let request = serde_json::json!({"key": key, "command": command});
            let receipt = client::json_call(
                &endpoint,
                Path::new(&credential),
                "commands",
                Some(&request),
            )
            .map_err(|error| {
                format!("{error}; retry the same thread and text with AC_REPLY_KEY={key}")
            })?;
            print(&receipt).map_err(|error| {
                format!("{error}; retry the same thread and text with AC_REPLY_KEY={key}")
            })?;
        }
        ["work-index", page, who @ ..] => work_index::run(page.parse()?, who)?,
        ["show", e, k] => print(&client::call(e, Path::new(k), "state", None)?)?,
        ["waits", endpoint, credential] => {
            let view = client::call(endpoint, Path::new(credential), "state", None)?;
            print(&brief::waits(&view)?)?;
        }
        ["task", endpoint, credential, task] => print(&client::task(endpoint, credential, task)?)?,
        ["look", endpoint, credential] => {
            let view = client::board_call(endpoint, Path::new(credential))?;
            let offer = &view["idle_offer"];
            let capacity = crate::slots::availability().ok();
            let mut lines = board_text::board_lines(&view, endpoint, credential);
            let offer_drill = "'.idle_offer'";
            lines.push(match capacity {
                Some((free, limit)) => {
                    format!("empty slots {free} of {limit} (this CLI, ac slot list)")
                }
                None => "empty slots unknown (this CLI, check ac slot list)".to_owned(),
            });
            let availability =
                crate::slots::generated::vacancy_note(capacity.map(|(free, _)| free as u64));
            match offer["goals"].as_array() {
                Some(goals) if !goals.is_empty() => {
                    for goal in goals {
                        let seconds = goal["idle_seconds"]
                            .as_u64()
                            .map_or("기록 없음".to_owned(), |n| format!("{n} seconds"));
                        for candidate in goal["candidates"].as_array().into_iter().flatten() {
                            lines.push(format!(
                                "candidate {} {}{availability} idle {seconds} since {} goal {} {offer_drill}",
                                candidate["task"].as_str().unwrap_or("?"),
                                candidate["title"].as_str().unwrap_or(""),
                                goal["idle_since"].as_str().unwrap_or("기록 없음"),
                                goal["goal"].as_str().unwrap_or("?"),
                            ));
                        }
                    }
                }
                _ => lines.push(format!("candidate 없음 {offer_drill}")),
            }
            match offer["held"].as_array() {
                Some(held) if !held.is_empty() => {
                    for item in held {
                        lines.push(format!(
                            "held {} {} by {} {offer_drill}",
                            item["task"].as_str().unwrap_or("?"),
                            item["title"].as_str().unwrap_or(""),
                            item["by"].as_str().unwrap_or("기록 없음"),
                        ));
                    }
                }
                _ => lines.push(format!("held 없음 {offer_drill}")),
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
        ["reach", endpoint, credential, host @ ..] if host.len() <= 1 => {
            let route = match host.first() {
                Some(host) => {
                    crate::journal::store::validate_key(host)?;
                    format!("reach?host={host}")
                }
                None => "reach".to_owned(),
            };
            let reading = client::call(endpoint, Path::new(credential), &route, None)?;
            print(&reading)?;
            // A roster that was not read or a machine it does not name is a failure, not an
            // empty list.
            if let Some(problem) = reading["problem"].as_str() {
                return Err(problem.into());
            }
        }
        ["task-sources", endpoint, credential, task] => {
            crate::journal::store::validate_key(task)?;
            print(&task_sources::read(endpoint, Path::new(credential), task)?)?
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
mod tests;
