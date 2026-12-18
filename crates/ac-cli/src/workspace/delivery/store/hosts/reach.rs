//! One reading of every machine for the commander and main: whether each Overlord answers, whose
//! each pane is, whether ac may type there, and what an unregistered agent session lacks. It only
//! reads; the verdict on typing is the delivery rule itself, never a second one.
use super::{
    HostRead,
    generated::{self, Receiver},
    matching_pane, overlord, read_host, runs,
};
use crate::{storage, workspace::Result};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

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

/// What an agent pane no session is registered for lacks before ac can exchange messages with
/// it, each line from this reading; what cannot be seen from here is said so.
fn missing(pane: &overlord::Pane, host: &str, seat: Option<&Value>) -> Vec<String> {
    let mut lines = vec![];
    match pane.session_id.as_deref() {
        None => lines.push("Overlord reports no session ID for this pane, so it cannot be registered yet; a Codex session gets one after its first turn".to_owned()),
        Some(id) => lines.push(format!("No workspace session is registered with provider session {id}; register it as docs/Install.md (Start the session and register it) shows, with engine {} and a label naming {host}", pane.agent)),
    }
    if pane.state_approx {
        lines.push("Overlord identifies this session only approximately, so ac would refuse to type into it even after registration; docs/Install.md (Start the session and register it) gives the start flags that make it exact".to_owned());
    }
    lines.push("Not observed from here: a credential for the session on that machine and that machine's route to this workspace, which the session needs to answer".to_owned());
    lines.push(match seat {
        Some(reading) => format!("Seat reading for {} on {host}: {reading}; it governs automatic starts only, not messages", pane.agent),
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
    // Each host is read at once and alone: a slow or absent one costs its own timeout only.
    let hosts: Vec<HostRead> = std::thread::scope(|scope| {
        let reads: Vec<_> = listed
            .iter()
            .map(|(name, url)| scope.spawn(move || read_host(url.clone(), name.clone())))
            .collect();
        reads
            .into_iter()
            .filter_map(|read| read.join().ok())
            .collect()
    });
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let registered = db
        .prepare("SELECT id,json_extract(document,'$.provider_session') FROM workspace_sessions")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let local = hosts.first().map(|h| h.name.clone()).unwrap_or_default();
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
                            row["receiver"] = json!(word(known));
                            row["input"] = json!(
                                generated::receiver_certain(known)
                                    && holder == Some(host.name.as_str())
                            );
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
