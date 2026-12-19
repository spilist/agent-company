//! One tick on a peer: follow the worker this machine started, or reserve one ready task from
//! the controller and start a CLI for it. Every act that needs workspace authority goes to the
//! controller through COMMAND; the peer keeps only the started worker's own key.
use super::{Result, network, overlord, retire, rotation, rules, seat, survey};
use crate::{
    slots,
    workspace::{
        repositories,
        server::{Actor, ApiResult, App, blocking},
        worker::{StartFailure, agy, base, generated, held, outcome, reclaim, resume, window},
    },
};
use axum::extract::{Extension, Query, State};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};

mod key;
pub(in crate::workspace::worker) mod transport;
use key::{finish, keep, key_path};
use transport::ask;

fn launch(
    store: &Path,
    [endpoint, target, base]: [&str; 3],
    reply: &Value,
) -> std::result::Result<Value, StartFailure> {
    let text = |field: &str| reply[field].as_str().unwrap_or_default().to_owned();
    let (name, task, slug, tail) = (text("name"), text("task"), text("repository"), text("tail"));
    crate::journal::store::validate_key(&name)?;
    let checkout = repositories::checkout(&slug)
        .ok_or_else(|| format!("This machine has no checkout for repository {slug}"))?;
    let skip: Vec<String> = serde_json::from_value(reply["skip"].clone())?;
    let selected = rotation::select_with(store, base, &|| Ok(skip.clone()))?;
    let mut record = json!({"task":task,"agent":selected.agent,"peer":true,"peer_store":store});
    record["account_binding"] = serde_json::to_value(&selected.binding)?;
    selected.record(&mut record);
    let key = key_path(store, &name)?;
    if let Some(hold) = network::hold(store) {
        return Ok(hold);
    }
    use super::super::window::Window;
    let record = match window(
        [&name, &task, endpoint, target],
        base,
        (&checkout, "HEAD"),
        &key,
        &tail,
        record,
        None,
    )? {
        Window::Held(hold) => return Ok(hold),
        Window::Started(record, _) => record,
    };
    Ok(json!({"act":"started","name":name,"task":record["task"],
        "agent":record["agent"],"pane":record["pane"]}))
}

/// What `follow` reads about its own worker, served as `/worker-facts?task=TASK` for the session
/// of the presented key only. The same rows `/state` shows, without the rest of the workspace, so
/// the answer includes only the current take and bounded observation evidence.
/// A revoked grant still counts, and an absent task gives false facts, as in `/state`.
fn own_facts(root: &Path, session: &str, task: &str, release: bool) -> Result<Value> {
    let mut db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != crate::journal::store::SCHEMA_VERSION {
        return Err("Workspace journal schema does not match this server".into());
    }
    let text = |sql: &str, parameters: &[&str]| -> Result<Option<String>> {
        let parameters = rusqlite::params_from_iter(parameters);
        Ok(tx
            .query_row(sql, parameters, |row| row.get(0))
            .optional()?
            .flatten())
    };
    let target = format!("task:{task}");
    let authority = retire::revoked(&tx, session, task)?;
    let cancelled = retire::cancelled(&tx, root, session, task)?;
    let route = text(
        "SELECT id FROM workspace_threads WHERE session=?1 AND target_key=?2 ORDER BY id=?3 DESC LIMIT 1",
        &[session, &target, task],
    )?;
    let task = retire::task_document(&tx, task)?;
    let registered = text(
        "SELECT document FROM workspace_sessions WHERE id = ?1",
        &[session],
    )?
    .map(|document| serde_json::from_str::<super::Session>(&document))
    .transpose()?;
    let mut facts = json!({
        "grant": text("SELECT id FROM workspace_grants WHERE id = ?1", &[&format!("{session}-grant")])?.is_some(),
        "taken": task.as_ref().is_some_and(|t| t.sorties.iter().any(|s| s.owner == session)),
        "reported": retire::reported(task.as_ref(), session),
        "assigned": route.is_some(),
        "routed": authority == Some(false) && task.as_ref().is_some_and(|t| route.as_deref() == Some(t.id.as_str())),
        "phase": task.as_ref().map(|t| &t.state.phase),
        "generation": task.as_ref().map(|t| t.state.generation),
        "route_generation": tx.query_row("SELECT generation FROM workspace_threads WHERE id=?1 AND session=?2", [task.as_ref().map(|t| t.id.as_str()).unwrap_or(""), session], |r| r.get::<_, i64>(0)).optional()?,
        "provider_session": registered.as_ref().map(|s| &s.provider_session),
    });
    if rules::peer_silent(cancelled, authority == Some(true))
        || (facts["reported"] == true && retire::active(&tx, session)?)
    {
        facts["retiring"] = json!(true);
    }
    if let (Some(reg), Some(task)) = (registered, task)
        && let Some(take) = task.sorties.iter().find(|s| {
            Some(&s.id) == task.current_sortie.as_ref()
                && s.owner == session
                && task.state.phase == crate::journal::generated::Phase::Running
        })
    {
        facts["sortie"] = json!(take);
        facts["engine"] = json!(reg.engine);
        facts["idle"] = json!(outcome::Episode::last(&tx, &task.id, &take.id)?);
        if reg.engine == "opencode" {
            let mut notices = tx.prepare("SELECT id FROM workspace_comments WHERE thread=?1 AND actor=?2 AND id LIKE 'worker-limit-%' ORDER BY sequence DESC LIMIT 2")?;
            facts["comments"] = json!(
                notices
                    .query_map([&task.id, session], |r| Ok(
                        json!({"id":r.get::<_,String>(0)?})
                    ))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            );
        }
    }
    if release {
        facts["limit_sequence"] = json!(reclaim::limit_sequence(&tx, session)?);
    }
    Ok(facts)
}

#[derive(serde::Deserialize)]
pub(in crate::workspace) struct Observed {
    task: String,
    retirement: Option<bool>,
    release: Option<bool>,
}

/// GET handler for `/worker-facts`: [`own_facts`] of the presented key's session, never another's.
pub(in crate::workspace) async fn serve_facts(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Query(Observed {
        task,
        retirement,
        release,
    }): Query<Observed>,
) -> ApiResult {
    blocking(move || {
        crate::journal::store::validate_key(&task)?;
        let facts = own_facts(&app.root, &actor, &task, release == Some(true))?;
        // Older peers might type exit into an idle cancelled worker, or
        // release its slot on a missed listing. They still run discovery.
        if facts["retiring"] == true && retirement != Some(true) {
            let problem = "Update the peer before cleaning up this cancelled worker";
            if let Some(host) = super::host::starter(&app.root, &actor) {
                super::host::note(&app.root, &host, "refusal", Some(problem), None);
            }
            return Err(problem.into());
        }
        Ok(facts)
    })
    .await
}

fn follow(store: &Path, endpoint: &str, base: &str, command: &[&str], name: &str) -> Result<Value> {
    let (token, tree, files, record) = held(name)?;
    let (status, marked, child) = window::markers(&token, &files)?;
    let ours = |p: &&overlord::Pane| {
        let shell = json!(p.pid) == record["pid"] && json!(p.started) == record["started"];
        json!(p.pane) == record["pane"] && (shell || Some(p.pid.to_string()) == child)
    };
    let here = |p: &&overlord::Pane| ours(p) && json!(p.cwd) == record["cwd"];
    let panes = overlord::sessions(base)?;
    let key = key_path(store, name)?;
    let read = |release| transport::facts(endpoint, &key, &record["task"], release);
    let seen = read(false)?;
    let recheck = |release| transport::recheck(read(release)?, &seen, release);
    let pane = panes.iter().find(ours);
    let acp = record["agent"] == "agy";
    let (agent, certain, mut launch) =
        agy::observe(&files, &record, &panes, pane, child.as_deref());
    let dirty = !slots::uncommitted(&tree)?.is_empty();
    let facts = generated::Facts {
        gone: pane.is_none(),
        matching: pane.as_ref().is_some_and(here),
        marked,
        registered: key.exists() && seen["grant"] == true,
        certain: certain.is_some(),
        exited: status.is_some(),
        taken: seen["taken"] == true,
        reported: seen["reported"] == true,
        rested: agent.is_some_and(outcome::rested),
        dirty,
        assigned: seen["assigned"] == true,
        alive: agent.is_some(),
    };
    let standing = generated::peer_stand(&facts, seen["retiring"] == true);
    let (pre_take, pre_limit) =
        super::super::limit_peer::peer_pre_take(&seen, key.exists(), facts.rested, agent);
    let mut act = generated::standing_act(standing);
    let limit_note = if act == generated::Act::Release {
        None
    } else {
        super::super::limit_peer::peer_check(
            &record, agent, &facts, &seen, pre_take, name, &token, &files, base, endpoint, &key,
        )?
    };
    if pre_limit {
        act = generated::Act::Look;
    }
    let mut says = super::super::limit_recovery::note_says(
        generated::standing_says(standing),
        standing,
        limit_note,
        pre_limit,
    );
    let agent_name = record["agent"].as_str().unwrap_or_default();
    let pane_id = record["pane"].as_str();
    let request = record["request"].as_str().unwrap_or_default();
    if generated::trust_alert(&facts, child.is_some(), true)
        && !files.join("trust-asked").exists()
        && let Some(pane_id) = pane_id
        && overlord::screen(base, pane_id).is_ok_and(|screen| {
            ac_agents::agent(agent_name).is_some_and(|a| a.trust_prompt(&screen))
        })
    {
        ask(
            command,
            &json!({"op":"trust","name":name,"agent":agent_name,"request":request}),
        )?;
        window::write(&token, files.join("trust-asked"), "")?;
    }
    let empty = acp && agy::unentered(&files);
    if agy::wait(&record, act, status.is_some() || empty, &panes)
        && !(empty && act == generated::Act::Close && agy::blank_shell(base, &record, &panes))
    {
        act = generated::Act::Wait;
        says = "Waiting for agy to exit and its pane to disappear".into();
    }
    if agy::retry_peer(
        standing,
        launch.as_ref(),
        &seen,
        agy::read_generation(&files),
    ) {
        act = generated::Act::Register;
    }
    match (act, pane_id, certain.as_deref()) {
        (generated::Act::Register, _, Some(session)) => {
            if let Some(r) = launch.as_mut() {
                r.confirm(&token, &files, &record, base)?;
            }
            if let Some(mut hold) = network::hold(store) {
                hold["name"] = json!(name);
                return Ok(hold);
            }
            let reply = ask(
                command,
                &json!({"op":"register","name":name,"agent":agent_name,"provider_session":session}),
            )?;
            if reply["act"] == "registered" {
                if let Some(mut hold) = network::hold(store) {
                    hold["name"] = json!(name);
                    return Ok(hold);
                }
                if let Some(r) = launch.as_mut() {
                    r.confirm(&token, &files, &record, base)?;
                }
                if launch.is_some() {
                    let generation = reply["generation"]
                        .as_u64()
                        .ok_or("Missing ACP reservation generation")?;
                    let route = reply["route_generation"]
                        .as_u64()
                        .ok_or("Missing ACP route generation")?;
                    agy::bind_generation(&token, &files, (generation, route))?;
                }
                keep(store, name, reply["key"].as_str().unwrap_or_default())?;
                if let Some(r) = launch {
                    r.retry(
                        endpoint,
                        &key,
                        &record["task"],
                        agy::read_generation(&files).ok_or("Missing ACP generation")?,
                    )?;
                }
            } else if acp {
                act = generated::Act::Look;
                says = "Registration refused. Waiting for ACP shutdown".into();
            } else if dirty {
                act = generated::Act::Look;
                says =
                    format!("Look: registration was refused and the slot holds changes: {reply}");
            } else if let Some(pane_id) = pane_id
                && overlord::sessions(base)?.iter().any(|p| here(&p))
            {
                // The CLI holds no key. Close its window and mark it ended; a later tick releases
                // the slot through the ordinary release once the pane is seen gone.
                overlord::close(base, pane_id)?;
                window::write(&token, files.join("exit"), "")?;
                act = generated::Act::Close;
                says = format!("Refused by the controller; closing the window: {reply}");
            } else {
                act = generated::Act::Look;
                says = format!("Look: registration was refused and the pane moved: {reply}");
            }
        }
        (generated::Act::Exit, Some(pane_id), _) => {
            recheck(false)?;
            let worker =
                ac_agents::worker::worker(agent_name).ok_or("AGENT is not a known agent")?;
            let session = seen["provider_session"].as_str();
            let refused = match (&status, session) {
                (None, Some(session)) => {
                    let id = format!("{request}-exit");
                    if worker.exit_key {
                        overlord::exit_key(base, pane_id, session, &id, worker.exit)?
                    } else {
                        overlord::keys(base, pane_id, Some(session), &id, worker.exit)?
                    }
                }
                (None, None) => Some("no registered session to type into".to_owned()),
                _ => None,
            };
            match refused {
                None => window::write(&token, files.join("exit"), "")?,
                Some(reason) => {
                    act = generated::Act::Look;
                    let summary =
                        super::super::exit_summary::peer_exit_summary(name, pane_id, &reason);
                    says = format!("Look: {summary}");
                }
            }
        }
        (generated::Act::Close, Some(pane_id), _) => {
            let fresh = overlord::sessions(base)?;
            if !fresh.iter().any(|p| here(&p))
                || (acp && !(agy::unentered(&files) && agy::blank_shell(base, &record, &fresh)))
            {
                return Err("The pane changed; nothing was closed".into());
            }
            recheck(false)?;
            overlord::close(base, pane_id)?;
        }
        (generated::Act::Release, ..) => {
            let cwd = record["cwd"].as_str().unwrap_or_default();
            if let Some((live, program)) = reclaim::live_in_slot(base, cwd, &tree)? {
                act = generated::Act::Look;
                says = format!("Look: pane {live} still runs {program} in the slot of {name}");
            } else {
                match super::super::limit_recovery::release_guard(
                    &files,
                    endpoint,
                    &key,
                    name,
                    || recheck(agent_name == "opencode"),
                ) {
                    Ok(_guard) => finish(store, command, name, &token)?,
                    Err(error) => {
                        act = generated::Act::Look;
                        says = format!(
                            "Look: worker {name} free-limit board reading could not be cleared; keeping the slot to retry. {error}"
                        );
                    }
                }
            }
        }
        _ => {}
    }
    Ok(
        json!({"name":name,"task":record["task"],"agent":agent_name,"session":certain,
        "registered":facts.registered,"taken":facts.taken,"reported":facts.reported,
        "status":status,"standing":standing,"act":act,"says":says}),
    )
}

/// One tick of the peer service. With TARGET as the pane beside which windows open.
///
/// Every worker this peer started is followed, each on its own: one worker's failure, or a worker
/// that waits because its CLI's input cannot be read, is reported in its own entry and never keeps
/// the others or a new reservation from progressing. A failure every worker shares (Overlord's
/// session list) stops the tick before anything is reserved. The tick fails, after the reserve
/// step, when any worker needs a person, so a held worker stays visible on every tick.
pub(in crate::workspace::worker) fn tick(
    store: &Path,
    endpoint: &str,
    target: &str,
    command: &[&str],
) -> Result<Value> {
    let base = base()?;
    crate::storage::create_directory(store)?;
    let store = fs::canonicalize(store)?;
    // Overlapping ticks would both be handed the same replayed reservation; one runs at a time.
    let _tick = resume::serialize_launches(&store)?;
    overlord::sessions(&base)?;
    let mut workers = Vec::new();
    for (owner, _) in resume::held()? {
        if held(&owner).is_ok_and(|(_, _, _, record)| record["peer"] == true) {
            workers.push(
                follow(&store, endpoint, &base, command, &owner).unwrap_or_else(
                    |error| json!({"name":owner,"act":"look","says":format!("Look: {error}")}),
                ),
            );
        }
    }
    let reserve = start(&store, endpoint, target, &base, command)
        .unwrap_or_else(|error| json!({"act":"look","says":format!("Look: {error}")}));
    let looking: Vec<&str> = workers
        .iter()
        .chain([&reserve])
        .filter(|w| w["act"] == "look")
        .filter_map(|w| w["says"].as_str())
        .collect();
    let mut answer = json!({"act":reserve["act"],"reserve":reserve,"workers":workers});
    if !looking.is_empty() {
        answer["act"] = json!("look");
        answer["says"] = json!(looking.join("; "));
    }
    Ok(answer)
}

/// Choose one local fit. Discovery also recovers a lost reply without opening a second window.
fn start(
    store: &Path,
    endpoint: &str,
    target: &str,
    base: &str,
    command: &[&str],
) -> Result<Value> {
    let free = seat::free_slots()?;
    if free == 0 {
        return Ok(json!({"act":"idle","free_slots":0}));
    }
    if let Some(hold) = network::hold(store) {
        return Ok(hold);
    }
    let (survey, _) = survey(base)?;
    let request = json!({"op":"discover","survey":survey,"free_slots":free});
    let mut reply = ask(command, &request)?;
    if reply["act"] == "offers" {
        let local = resume::held()?;
        let mapped = repositories::checkouts();
        let mut blocked = None;
        let offers = reply["offers"].as_array().ok_or("Missing peer offers")?;
        let mut reason = rules::PeerPick::Unmapped;
        let choice = offers.iter().find(|row| {
            let available =
                crate::workspace::worker::seat_policy::peer_repository_ready(row, &mapped);
            let held = row["task"]
                .as_str()
                .is_none_or(|id| resume::already_held(&local, id, true));
            reason = rules::peer_pick(available, held, blocked.is_some());
            if reason == rules::PeerPick::Held {
                blocked.get_or_insert(&row["task"]);
            }
            reason == rules::PeerPick::Select
        });
        let Some(choice) = choice else {
            let mut wait = json!({"act":"idle","reason":reason,"held":reply["held"]});
            if reason == rules::PeerPick::Held {
                let task = blocked.ok_or("Missing held task")?;
                wait["act"] = json!("look");
                wait["task"] = task.clone();
                wait["says"] = json!(format!(
                    "Look: this peer still holds a slot for task {task}"
                ));
            }
            return Ok(wait);
        };
        // Discovery can outlive the path it started on. Do not claim an offer on a restricted link.
        if let Some(mut hold) = network::hold(store) {
            hold["held"] = reply["held"].take();
            return Ok(hold);
        }
        let claim = json!({"op":"reserve","choice":choice,"survey":survey,"repositories":[choice["repository"]],"free_slots":seat::free_slots()?});
        let result = ask(command, &claim)?;
        if result["act"] == "reserved" && result["task"] != choice["task"] {
            return Err("Controller returned a different task".into());
        }
        reply = result;
    }
    if reply["act"] != "reserved" {
        return Ok(reply);
    }
    let name = reply["name"].as_str().unwrap_or_default().to_owned();
    let holding = resume::held()?;
    if holding.iter().any(|(owner, _)| owner == &name) {
        if held(&name).is_ok() {
            return Ok(json!({"act":"following","name":name,"task":reply["task"]}));
        }
        // A slot labelled NAME without a readable record: never claim a second one.
        return Ok(json!({"act":"look","name":name,
            "says":format!("Look: a slot is held for {name} without its start record")}));
    }
    let task = reply["task"].as_str().unwrap_or_default();
    if resume::already_held(&holding, task, true) {
        // The controller finished an earlier worker of TASK whose slot this peer still holds,
        // as after a lost finish reply: a second slot for one task waits for that one's release.
        return Ok(json!({"act":"look","name":name,"task":task,
            "says":format!("Look: this peer still holds a slot for task {task}; {name} is not started")}));
    }
    // A slow or replayed reservation is never evidence of the current path.
    if let Some(hold) = network::hold(store) {
        return Ok(hold);
    }
    match launch(store, [endpoint, target, base], &reply) {
        Ok(answer) => Ok(answer),
        Err(failure) => {
            // Only a start that holds no slot gives its reservation back; an uncertain window
            // keeps the slot, and the next tick follows it.
            if resume::held()?.iter().all(|(owner, _)| owner != &name) {
                finish(store, command, &name, "")?;
            }
            Err(failure.message.into())
        }
    }
}
