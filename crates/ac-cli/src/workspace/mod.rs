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
mod help;

mod idle_offer;
mod images;
mod landing;
mod lifecycle;
mod links;
pub mod look;
mod mcp;
mod operations;
mod owed;
mod partition;
mod perf;
mod promise_alerts;
mod promise_candidates;
#[allow(dead_code)]
mod promise_detection;
#[allow(dead_code)]
mod promise_evaluation;
mod promise_findings;
mod promise_generated;
mod promise_judge;
mod promise_outcomes;
pub(crate) mod promise_screening;
#[cfg(test)]
mod promise_screening_more_tests;
#[cfg(test)]
mod promise_screening_tests;
mod promises;
mod provider;
mod push;
mod readings;
mod record_command;
mod reply_config;
mod report_commit;
mod repository_rules;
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
        ["--help" | "-h"] => println!("{}", help::HELP),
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
            let request = serde_json::to_value(request)?;
            print(&client::acting_call(
                endpoint,
                Path::new(credential),
                acting.first().map(Path::new),
                "commands",
                Some(&request),
            )?)?;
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
            return Err(help::HELP.into());
        }
        ["work", thread, title, requirements, consumer, tail @ ..] => {
            record_command::work(thread, title, requirements, consumer, tail)?
        }
        ["interpret", thread, title, intent, tail @ ..] => {
            record_command::interpret(thread, title, intent, tail)?
        }
        ["promise", thread, body, deadline, tail @ ..] => {
            record_command::promise(thread, body, deadline, tail)?
        }
        [
            "message-outcome",
            thread,
            source,
            kind,
            reference,
            tail @ ..,
        ] => record_command::message_outcome(thread, source, kind, reference, tail)?,
        ["dismiss-finding", thread, finding, reason] => {
            record_command::dismiss_finding(thread, finding, reason)?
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
        ["show", endpoint, credential] => print(&client::call(
            endpoint,
            Path::new(credential),
            "state",
            None,
        )?)?,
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
        _ => return Err(help::HELP.into()),
    }
    Ok(())
}
#[cfg(test)]
mod tests;
