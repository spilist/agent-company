//! One reading of every machine for the commander and main: whether each Overlord answers, whose
//! each pane is, whether ac may type there, and what an unregistered agent session lacks. It only
//! reads; the verdict on each registered pane is the delivery rule itself, never a second one.
use super::{
    HostRead,
    generated::{self, Receiver},
    matching_pane, overlord, read_host, runs,
};
use crate::{storage, workspace::Result};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const TYPING: &str = "ac types only into a pane it opened in that same call, a pane whose provider session equals a registered session's on the one machine holding it, and the exit keys of a worker it started. Nothing here is typed by this reading. Do not call Overlord's keys or terminal-create by hand.";

/// The delivery verdict for PROVIDER across the machines read, with the machine holding it.
fn verdict<'a>(hosts: &'a [HostRead], provider: &str) -> (Receiver, Option<&'a str>) {
    let holding: Vec<&HostRead> = hosts
        .iter()
        .filter(|host| matching_pane(host, provider).is_some())
        .collect();
    let panes: Vec<&overlord::Pane> = holding
        .first()
        .and_then(|host| host.panes.as_deref())
        .unwrap_or_default()
        .iter()
        .filter(|pane| runs(provider, pane))
        .collect();
    let downed = generated::down(&hosts.iter().map(|h| h.panes.is_some()).collect::<Vec<_>>());
    let known = generated::addressed(
        true,
        downed,
        holding.len() > 1,
        &crate::workspace::delivery::facts(&panes),
        false,
    );
    (known, holding.first().map(|host| host.name.as_str()))
}

fn word(known: Receiver) -> String {
    format!("{known:?}").to_lowercase()
}

const APPROXIMATE: &str = "Overlord identifies this session only approximately, so ac refuses to type into it, registered or not; connecting such a session without reopening it is not available yet";

/// What an agent pane no session is registered for lacks before ac can exchange messages with
/// it, each line from this reading; what cannot be seen from here is said so.
fn missing(pane: &overlord::Pane, host: &str, seat: Option<&Value>) -> Vec<String> {
    let mut lines = vec![];
    if pane.state_approx {
        lines.push(APPROXIMATE.to_owned());
    }
    let then = if pane.state_approx {
        "registering it would not yet let ac type to it".to_owned()
    } else {
        format!(
            "register it as docs/Install.md (Start the session and register it) shows, with engine {} and a label naming {host}",
            pane.agent
        )
    };
    match pane.session_id.as_deref() {
        None => lines.push("Overlord reports no session ID for this pane, so it cannot be registered yet; some CLIs get one only after their first turn".to_owned()),
        Some(id) => lines.push(format!("No workspace session is registered with provider session {id}; {then}")),
    }
    lines.push("Not observed from here: a credential for the session on that machine and that machine's route to this workspace, which the session needs to answer".to_owned());
    let word = |value: &Value, yes: &str, no: &str| match value.as_bool() {
        Some(true) => yes.to_owned(),
        Some(false) => no.to_owned(),
        None => format!("{yes} unknown"),
    };
    lines.push(match seat {
        Some(cli) => format!(
            "Automatic starts of {} on {host}, which messages do not depend on: profile {}, {}, {}",
            pane.agent,
            cli["profile"].as_str().unwrap_or("unread"),
            word(&cli["configured"], "enabled in that machine's configuration", "disabled in that machine's configuration"),
            word(&cli["skipped"], "skipped by the seat switch", "not skipped by the seat switch"),
        ),
        None => format!("No current seat reading for {} on {host}, so why automatic starts report it unavailable is not observed", pane.agent),
    });
    lines
}

/// The reading. BASE is the workspace's Overlord, ONLY one roster name to keep, SETTINGS each
/// machine's CLI settings by roster name as the seat reads them.
pub(in crate::workspace) fn reach(
    root: &Path,
    base: Option<&str>,
    only: Option<&str>,
    settings: BTreeMap<String, Value>,
) -> Result<Value> {
    let Some(base) = base else {
        return Ok(
            json!({"problem":"This workspace has no Overlord address (AC_OVERLORD), so no machine can be read","hosts":[]}),
        );
    };
    let listed = match overlord::hosts(base) {
        Ok(listed) => listed,
        Err(error) => {
            return Ok(
                json!({"problem":format!("The Overlord roster was not read, so which machines exist is unknown: {error}"),"hosts":[]}),
            );
        }
    };
    let names: Vec<&str> = listed.iter().map(|(name, _)| name.as_str()).collect();
    if let Some(only) = only
        && !names.contains(&only)
    {
        return Ok(
            json!({"problem":format!("{only} is not in this Overlord's roster; roster names: {}", names.join(", ")),"roster":names,"hosts":[]}),
        );
    }
    let unlisted: Vec<&String> = settings
        .keys()
        .filter(|k| !names.contains(&k.as_str()))
        .collect();
    let hosts = read_all(&listed, read_host);
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let registered = db
        .prepare("SELECT id,json_extract(document,'$.provider_session') FROM workspace_sessions")?
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let registered: Vec<(String, String)> = registered
        .into_iter()
        .filter_map(|(id, provider)| Some((id, provider?)))
        .collect();
    let local = names[0];
    let rows: Vec<Value> = hosts
        .iter()
        .filter(|host| only.is_none_or(|only| host.name == only))
        .map(|host| {
            let seat = settings.get(&host.name);
            let panes = host.panes.as_ref().map(|panes| {
                panes
                    .iter()
                    .map(|pane| {
                        let sessions: Vec<&str> = registered
                            .iter()
                            .filter(|(_, provider)| runs(provider, pane))
                            .map(|(id, _)| id.as_str())
                            .collect();
                        let agent = !pane.agent.is_empty() && pane.agent != "shell";
                        let mut row = json!({"pane":pane.pane,"agent":pane.agent,"state":pane.state,
                            "approximate":pane.state_approx,"sessions":sessions,"input":false});
                        if let Some(provider) =
                            pane.session_id.as_deref().filter(|_| !sessions.is_empty())
                        {
                            let (known, holder) = verdict(&hosts, provider);
                            let input = generated::receiver_certain(known)
                                && holder == Some(host.name.as_str());
                            row["receiver"] = json!(word(known));
                            row["input"] = json!(input);
                            if known == Receiver::Approximate {
                                row["problem"] = json!(APPROXIMATE);
                            } else if !input {
                                row["problem"] = json!(format!("ac cannot tell which pane to type into: the delivery rule reads {}", word(known)));
                            }
                        } else if agent {
                            let cli = seat
                                .and_then(|s| {
                                    s["fresh"]
                                        .as_bool()
                                        .filter(|f| *f)
                                        .and(s["clis"].as_array())
                                })
                                .and_then(|clis| {
                                    clis.iter().find(|c| c["name"] == json!(pane.agent))
                                });
                            row["provider_session"] = json!(pane.session_id);
                            row["missing"] = json!(missing(pane, &host.name, cli));
                        }
                        row
                    })
                    .collect::<Vec<_>>()
            });
            json!({"name":host.name,"local":host.name == local,"reached":host.panes.is_some(),
                "error":(!host.problem.is_empty()).then_some(&host.problem),
                "panes":panes,"settings":seat})
        })
        .collect();
    Ok(json!({"roster":names,"unlisted":unlisted,"hosts":rows,"typing":TYPING}))
}

fn read_all(listed: &[(String, String)], read: fn(String, String) -> HostRead) -> Vec<HostRead> {
    // Each host is read at once and alone: a slow or absent one costs its own timeout only.
    std::thread::scope(|scope| {
        let reads: Vec<_> = listed
            .iter()
            .map(|(name, url)| scope.spawn(move || read(url.clone(), name.clone())))
            .collect();
        let reads = reads.into_iter().zip(listed);
        reads
            .map(|(read, (name, url))| {
                read.join().unwrap_or_else(|_| HostRead {
                    name: name.clone(),
                    base: url.clone(),
                    panes: None,
                    problem: "the read of this machine failed inside the workspace".into(),
                    mismatched: false,
                })
            })
            .collect()
    })
}

pub(in crate::workspace) fn activity(
    root: &Path,
    listed: &[(String, String)],
) -> (BTreeMap<String, Value>, BTreeSet<String>) {
    let hosts = read_all(listed, |base, name| {
        let (panes, mismatched) = match overlord::activity(&base, &name) {
            Ok(Some(panes)) => (Some(panes), false),
            Ok(None) => (None, true),
            Err(_) => (None, false),
        };
        HostRead {
            base,
            name,
            panes,
            problem: String::new(),
            mismatched,
        }
    });
    let mismatched = hosts
        .iter()
        .filter(|host| host.mismatched)
        .map(|host| host.name.clone())
        .collect();
    (
        activity_counts(root, &hosts).unwrap_or_default(),
        mismatched,
    )
}

fn activity_counts(root: &Path, hosts: &[HostRead]) -> Result<BTreeMap<String, Value>> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let registered = db
        .prepare("SELECT json_extract(document,'$.provider_session') FROM workspace_sessions")?
        .query_map([], |r| r.get::<_, Option<String>>(0))?
        .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
    let mut output = BTreeMap::new();
    let mut receivers = BTreeMap::new();
    for host in hosts {
        let Some(panes) = &host.panes else { continue };
        let mut counts = Activity::default();
        for pane in panes {
            if pane.agent.is_empty() || pane.agent == "shell" {
                continue;
            }
            let Some(provider) = pane
                .session_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
            else {
                counts.unknown += 1;
                continue;
            };
            if pane.state_approx {
                counts.unknown += 1;
            } else if !registered.contains(&pane.session_id) {
                counts.other += 1;
            } else {
                let holder = receivers.entry(provider).or_insert_with(|| {
                    let (known, holder) = verdict(hosts, provider);
                    holder.filter(|_| generated::receiver_certain(known))
                });
                if *holder != Some(&host.name) {
                    counts.unknown += 1;
                } else if pane.pending_questions > 0 || pane.state == "needs_you" {
                    counts.waiting += 1;
                } else if generated::is_idle(&pane.state) {
                    counts.idle += 1;
                } else if pane.state == "working" {
                    counts.working += 1;
                } else {
                    counts.unknown += 1;
                }
            }
        }
        output.insert(host.name.clone(), serde_json::to_value(counts)?);
    }
    Ok(output)
}

#[derive(Default, serde::Serialize)]
struct Activity {
    working: usize,
    idle: usize,
    waiting: usize,
    unknown: usize,
    other: usize,
}
