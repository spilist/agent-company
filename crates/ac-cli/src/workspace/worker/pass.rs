use super::{Result, client, credentials, trust_alert, window};
use crate::{slots, workspace::delivery::overlord};
use serde_json::{Value, json};
use std::{fs, path::Path};

use super::generated::{Act, Facts};
use super::lost_seat::{lost_to_other, route_left};
use super::reclaim::{base, conversation, held, named, source};

/// The refusal of an agent whose composer overlord cannot read, such as OpenCode.
const UNREADABLE_COMPOSER: &str = "overlord: agent does not report whether its input is clear";

pub(super) fn pass(store: &Path, endpoint: &str, starter: &str, name: &str) -> Result<Value> {
    let (token, tree, files, record) = held(name)?;
    let (base, admin) = (base()?, store.join("administration.key"));
    let starter = Path::new(starter);
    let entered = fs::read_to_string(files.join("entered")).is_ok();
    let (status, marked, child) = window::markers(&token, &files)?;
    let ours = |p: &&overlord::Pane| {
        let shell = json!(p.pid) == record["pid"] && json!(p.started) == record["started"];
        json!(p.pane) == record["pane"] && (shell || Some(p.pid.to_string()) == child)
    };
    let here = |p: &&overlord::Pane| ours(p) && json!(p.cwd) == record["cwd"];
    let panes = overlord::sessions(&base)?;
    let view = client::json_call(endpoint, starter, "state", None)?;
    let grant = named(&view["grants"], "id", &json!(format!("{name}-grant")));
    let task_id = &record["task"];
    let task = named(&view["journal"]["tasks"], "id", task_id);
    let did =
        |list: &str, key: &str| task.is_some_and(|t| named(&t[list], key, &json!(name)).is_some());
    let assigned = view["threads"].as_array().is_some_and(|threads| {
        threads.iter().any(|thread| {
            thread["session"] == json!(name)
                && thread["target"] == json!({"kind":"task","id":record["task"]})
        })
    });
    let active = task.and_then(|t| super::outcome::active(t, name));
    // Cleanup includes sibling discussions and revoked grants. Observations need the live primary route.
    let routed = grant.is_some_and(|g| g["revoked_at"].is_null())
        && named(&view["threads"], "id", &record["task"]).is_some_and(|t| t["session"] == name);
    let last = match active.filter(|_| routed).and_then(|t| t["id"].as_str()) {
        Some(sortie) => {
            let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
            super::outcome::Episode::last(&db, record["task"].as_str().unwrap_or_default(), sortie)?
        }
        None => super::outcome::Episode::default(),
    };
    let pane = panes.iter().find(ours);
    let acp = record["agent"] == "agy";
    let (agent, certain, mut launch) =
        super::agy::observe(&files, &record, &panes, pane, child.as_deref());
    let alive = agent.is_some();
    let dirty = !slots::uncommitted(&tree)?.is_empty();
    let facts = Facts {
        gone: pane.is_none(),
        matching: pane.as_ref().is_some_and(here),
        marked,
        registered: credentials::path(store, Some(name))?.exists() && grant.is_some(),
        certain: certain.is_some(),
        exited: status.is_some(),
        taken: did("sorties", "owner"),
        reported: active.is_none() && did("reports", "actor"),
        rested: agent.is_some_and(super::outcome::rested),
        dirty,
        assigned,
        alive,
    };
    let acting = fs::read_to_string(starter)?;
    let acting = acting.split_once(':').map(|(session, _)| session);
    let restart = super::lost_restart::Restart {
        store,
        name,
        record: &record,
        starter: acting,
    };
    let displaced = restart.displaced(&tree, &view, &facts, &panes)?;
    // A take can commit while the state response or a pane lookup is in flight.
    // Check the recorded task before ordinary exit, close or release effects.
    let check_task = |action: &str| -> Result<()> {
        let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
        let current = super::machines::retire::task_document(
            &db,
            task_id.as_str().ok_or("Missing worker task")?,
        )?
        .ok_or("Missing worker task before cleanup")?;
        if task.is_none_or(|seen| {
            seen["state"] != json!(current.state)
                || seen["current_sortie"] != json!(current.current_sortie)
        }) {
            return Err(
                format!("The worker task changed before {action}. Keeping the slot.").into(),
            );
        }
        Ok(())
    };
    let recheck = || -> Result<()> {
        let now = client::json_call(endpoint, starter, "state", None)?;
        let current = overlord::sessions(&base)?;
        if !restart.displaced(&tree, &now, &facts, &current)?
            || (!facts.gone && !current.iter().any(|p| here(&p)))
            || !matches!(held(name)?, (ref claim, ref checkout, _, ref current) if checkout == &tree && claim == &token && current == &record)
            || !slots::uncommitted(&tree)?.is_empty()
        {
            return Err("Restart evidence changed; keeping the slot".into());
        }
        Ok(())
    };
    let pending = files.join("restart-exit");
    let standing = if displaced {
        super::generated::restart_standing(
            facts.gone,
            facts.exited,
            facts.rested,
            pending.try_exists()?,
        )
    } else {
        super::generated::stand(&facts)
    };
    let worker_key = credentials::path(store, Some(name))?;
    let registered = named(&view["sessions"], "id", &json!(name))
        .filter(|s| s["engine"] == record["agent"])
        .and_then(|s| s["provider_session"].as_str());
    let pre_take = active.is_none()
        && !displaced
        && task.is_some_and(|t| t["state"]["phase"] == "ready")
        && routed
        && facts.registered
        && !facts.taken
        && !facts.reported;
    let pre_limit = pre_take
        && facts.rested
        && agent
            .and_then(super::outcome::limit)
            .is_some_and(|limit| limit.kind == "free_limit");
    let no_sortie = Value::Null;
    let mut act = super::generated::standing_act(standing);
    let limit_note = if act == Act::Release {
        None
    } else if let Some(sortie) = active.filter(|_| !displaced) {
        super::outcome::Check {
            record: &record,
            agent,
            facts: &facts,
            assigned: routed,
            last: Some(last),
            registered,
            sortie,
            comments: &view["comments"],
            name,
            token: &token,
            files: &files,
        }
        .sync(&base, endpoint, &worker_key)?
    } else if pre_take {
        super::outcome::Check {
            record: &record,
            agent,
            facts: &facts,
            assigned: routed,
            last: None,
            registered,
            sortie: &no_sortie,
            comments: &view["comments"],
            name,
            token: &token,
            files: &files,
        }
        .sync(&base, endpoint, &worker_key)?
    } else {
        super::limit_recovery::cleanup(&super::limit_recovery::Context {
            name,
            token: &token,
            files: &files,
            endpoint,
            base: &base,
            key: &worker_key,
        });
        None
    };
    if pre_limit {
        act = Act::Look;
    }
    let mut says = super::limit_recovery::note_says(
        super::generated::standing_says(standing),
        standing,
        limit_note,
        pre_limit,
    );
    let send = |by: &Path, key: &str, acting: Option<&str>, command: Value| {
        let request = json!({"key":format!("{name}-{key}"),"acting":acting,"command":command});
        let proof = acting.map(|_| starter);
        client::acting_call(endpoint, by, proof, "commands", Some(&request))
    };
    let apply = |key: &str, command: Value| send(&admin, key, acting, command);
    let return_threads = || -> Result<()> {
        if displaced {
            return recheck();
        }
        check_task("cleanup")?;
        for thread in view["threads"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|thread| thread["session"] == name)
        {
            let thread_id = thread["id"]
                .as_str()
                .ok_or("Conversation has no identity")?;
            let generation = thread["generation"]
                .as_u64()
                .ok_or("Conversation has no generation")?;
            let command = json!({"operation":"return_thread","thread":thread_id,"generation":generation,"session":name});
            let digest = crate::storage::digest(thread_id.as_bytes());
            let sent = send(
                starter,
                &format!("return-{}-{generation}", &digest[..16]),
                None,
                command,
            );
            // A moved route releases the slot; a route still ours, or one that cannot be read, keeps it.
            if let Err(error) = sent {
                let current = client::json_call(endpoint, starter, "state", None);
                if current.is_ok_and(|now| route_left(&now, thread_id, name)) {
                    continue;
                }
                return Err(error);
            }
        }
        Ok(())
    };
    if super::generated::trust_alert(&facts, child.is_some(), true) {
        let agent = record["agent"].as_str().and_then(ac_agents::agent);
        let detected = record["pane"]
            .as_str()
            .and_then(|p| overlord::screen(&base, p).ok())
            .is_some_and(|screen| agent.is_some_and(|a| a.trust_prompt(&screen)));
        if super::generated::trust_alert(&facts, child.is_some(), detected) {
            trust_alert::trust_question(endpoint, starter, name, &files, &record, &view)?;
        }
    }
    if act != Act::Exit {
        super::reclaim::clear_exit_refusals(&files, endpoint, starter, name, acting, &view, &token);
    }
    if standing == super::generated::Standing::LeftWork {
        let _ =
            super::reclaim::show_ownerless(endpoint, starter, name, acting, &view, &tree, &token);
    }
    // A seat start that lost the race to a session already working the task, before any
    // registration or grant, holds nothing: close its pane so the standing flow releases the slot.
    let seat_state = if act == Act::Register {
        super::seat_backoff::started_by_seat(
            store,
            name,
            task_id.as_str().ok_or("Missing worker task")?,
        )?
    } else {
        None
    };
    if !acp
        && act == Act::Register
        && !facts.registered
        && !facts.taken
        && !facts.assigned
        && !dirty
        && seat_state.as_deref() == Some("confirmed")
        && lost_to_other(&view, task_id, name)
    {
        // Decide again on fresh state: one that registered, took or changed hands in between stays.
        let now = client::json_call(endpoint, starter, "state", None)?;
        if lost_to_other(&now, task_id, name) && slots::uncommitted(&tree)?.is_empty() {
            window::write(&token, files.join("exit"), "")?;
            act = Act::Close;
            says = format!(
                "Closing: session started for {task_id} lost the task to a session already working it; nothing was registered"
            );
        }
    }
    let (id, mut typed) = (record["request"].as_str().unwrap_or_default(), Value::Null);
    if super::agy::wait(&record, act, status.is_some(), &panes) {
        act = Act::Wait;
        says = "Waiting for agy to exit and its pane to disappear".into();
    }
    match (act, record["pane"].as_str(), certain.as_deref()) {
        (Act::Wait, _, Some(session))
            if standing == super::generated::Standing::Working
                && pre_take
                && registered == Some(session) =>
        {
            if let Some(mut r) = launch {
                if record["resume_report"].is_string() && !restart.assigned(&view)? {
                    return Err("Restart assignment changed before ACP retry".into());
                }
                r.confirm(&token, &files, &record, &base)?;
                r.retry(
                    endpoint,
                    &worker_key,
                    task_id,
                    super::agy::read_generation(&files).ok_or("Missing ACP generation")?,
                )?;
            }
        }
        (Act::Register, _, Some(session)) => {
            if let Some(r) = launch.as_mut() {
                r.confirm(&token, &files, &record, &base)?;
            }
            let thread = conversation(&view, &record["task"], name)?;
            if launch.is_some() {
                let generation = thread["basis"]["task"]["expected"]["generation"]
                    .as_u64()
                    .ok_or("Missing ACP assignment generation")?;
                let route = thread["generation"]
                    .as_u64()
                    .ok_or("Missing ACP route generation")?
                    + u64::from(thread["session"] != json!(name));
                super::agy::bind_generation(&token, &files, (generation, route))?;
            }
            apply(
                "register",
                json!({"operation":"register","session":name,"engine":record["agent"],"provider_session":session,"label":name}),
            )?;
            let scope = json!({"kind":"target","key":format!("task:{}", record["task"].as_str().unwrap_or_default())});
            apply(
                "grant",
                json!({"operation":"grant","session":name,"scope":scope,"capabilities":["work"],"source":source(&view, &record["task"])?,"reason":"Started as a worker for this task"}),
            )?;
            if thread["session"] != json!(name) {
                let mut assign = json!({"operation":"assign","thread":thread["id"],"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":name,"reason":"Started as a worker for this task", "resume_report":record["resume_report"], "resume_trigger":record["resume_trigger"]});
                // Only an explicit manual start or an exact restart may revise non-ready work.
                let legacy_restart = record.get("seat_start").is_none()
                    && record["resume_report"].is_string()
                    && record["resume_trigger"].is_string();
                if seat_state.is_some()
                    || (record["seat_start"].as_bool() != Some(false) && !legacy_restart)
                {
                    assign["seat_ready"] = json!(true);
                }
                send(starter, "assign", None, assign)?;
            }
            if record["resume_report"].is_string() {
                let now = client::json_call(endpoint, starter, "state", None)?;
                if !restart.assigned(&now)? {
                    return Err("Restart assignment changed before credential delivery".into());
                }
            }
            if let Err(error) = super::machines::registered(store, &base, name, &record) {
                eprintln!("Could not record the worker machine for {name}: {error}");
            }
            if let Some(r) = launch.as_mut() {
                r.confirm(&token, &files, &record, &base)?;
            }
            credentials::key(store, Some(name))?;
            if let Some(r) = launch {
                r.retry(
                    endpoint,
                    &worker_key,
                    task_id,
                    super::agy::read_generation(&files).ok_or("Missing ACP generation")?,
                )?;
            }
        }
        (Act::Exit, Some(pane), _) => {
            if displaced {
                recheck()?;
            } else {
                check_task("exit")?;
            }
            let agent = record["agent"].as_str().unwrap_or_default();
            let worker = ac_agents::worker::worker(agent).ok_or("AGENT is not a known agent")?;
            let exit = worker.exit;
            let session = named(&view["sessions"], "id", &json!(name));
            let session = session.and_then(|session| session["provider_session"].as_str());
            let mut refusal: Option<String> = None;
            let refused = match (&status, session) {
                (None, Some(session)) => {
                    let request = format!("{id}-exit");
                    // A lost reply may have sent the input. Only a definite refusal allows retry.
                    if displaced {
                        slots::with_claim(&token, |_| fs::File::create_new(&pending))??
                            .sync_all()?;
                    }
                    let refused = if worker.exit_key {
                        overlord::exit_key(&base, pane, session, &request, exit)?
                    } else {
                        overlord::keys(&base, pane, Some(session), &request, exit)?
                    };
                    typed = json!(refused.as_deref().unwrap_or(exit));
                    // An agent that cannot report a clear composer is never asked to exit;
                    // its report or wait is recorded, so the pane is closed instead.
                    if refused.as_deref() == Some(UNREADABLE_COMPOSER) && !displaced {
                        if !overlord::sessions(&base)?.iter().any(|p| here(&p)) {
                            return Err("The pane changed; nothing was closed".into());
                        }
                        overlord::close(&base, pane)?;
                        typed = json!("closed the pane");
                        false
                    } else if let Some(reason) = refused {
                        if displaced {
                            slots::with_claim(&token, |_| fs::remove_file(&pending))??;
                        }
                        refusal = Some(reason);
                        true
                    } else {
                        false
                    }
                }
                _ => status.is_none(),
            };
            if !refused {
                super::reclaim::clear_exit_refusals(
                    &files, endpoint, starter, name, acting, &view, &token,
                );
                // A displaced restart waits for enter's child status even after a guarded send.
                if !displaced {
                    window::write(&token, files.join("exit"), "")?;
                }
            } else {
                let reason = refusal.unwrap_or_else(|| "exit not typed".to_owned());
                if super::reclaim::record_exit_refusal(
                    &files, endpoint, starter, name, acting, &view, pane, &reason, &token,
                ) {
                    act = Act::Look;
                    says = format!(
                        "Look: {}",
                        super::reclaim::exit_summary(name, pane, &reason)
                    );
                }
            }
        }
        (Act::Close, Some(pane), _) => {
            if !displaced && !overlord::sessions(&base)?.iter().any(|p| here(&p)) {
                return Err("The pane changed; nothing was closed".into());
            }
            return_threads()?;
            overlord::close(&base, pane)?;
        }
        (Act::Release, ..) => {
            let live = super::reclaim::live_in_slot(
                &base,
                record["cwd"].as_str().unwrap_or_default(),
                &tree,
            )?;
            if let Some((pane_id, agent_name)) = live {
                let _ = super::reclaim::show_live_agent(
                    endpoint,
                    starter,
                    name,
                    acting,
                    &view,
                    &pane_id,
                    &agent_name,
                    &token,
                );
                act = Act::Look;
                says = format!(
                    "Look: worker {name} live agent in slot: pane {pane_id} still runs {agent_name}. Ask the pane owner to finish or exit, then run ac worker pass."
                );
            } else {
                let sequence = || {
                    let mut db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
                    super::reclaim::limit_sequence(&db.transaction()?, name)
                };
                let guard = (!displaced)
                    .then(|| {
                        super::limit_recovery::release_guard(
                            &files,
                            endpoint,
                            &worker_key,
                            name,
                            sequence,
                        )
                    })
                    .transpose();
                if let Err(error) = &guard {
                    act = Act::Look;
                    says = format!(
                        "Look: worker {name} free-limit board reading could not be cleared; keeping the slot to retry. {error}"
                    );
                } else {
                    return_threads()?;
                    if grant.is_some_and(|grant| grant["revoked_at"].is_null()) {
                        apply(
                            "revoke",
                            json!({"operation":"revoke","grant":format!("{name}-grant"),"reason":"The worker session ended"}),
                        )?;
                    }
                    super::reclaim::clear(
                        endpoint,
                        starter,
                        &view,
                        acting,
                        &token,
                        &[
                            super::reclaim::subject(name),
                            super::reclaim::live_subject(name),
                        ],
                    );
                    if displaced {
                        recheck()?;
                    } else {
                        super::reclaim::return_to_ready(endpoint, starter, name, &record["task"])?;
                        if !acp
                            && let Some(pane_id) = record["pane"].as_str()
                            && overlord::sessions(&base)?.iter().any(|p| here(&p))
                        {
                            overlord::close(&base, pane_id)?;
                        }
                        let _ = fs::remove_file(credentials::path(store, Some(name))?);
                    }
                    slots::release(&token, false)?;
                }
            }
        }
        _ => {}
    }
    Ok(
        json!({"task":record["task"],"pane":record["pane"],"entered":entered,"session":certain,"registered":facts.registered,"taken":facts.taken,"reported":facts.reported,"status":status,"typed":typed,"standing":standing,"act":act,"says":says}),
    )
}
