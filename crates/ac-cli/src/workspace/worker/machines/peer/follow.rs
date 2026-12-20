use super::*;

pub(super) fn follow(
    store: &Path,
    endpoint: &str,
    base: &str,
    command: &[&str],
    name: &str,
) -> Result<Value> {
    let (token, tree, files, record) = held(name)?;
    let (status, marked, child, close_intent) = window::markers(&token, &files)?;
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
    let agent = pane.filter(|p| p.agent != "shell" && !p.state_approx);
    let certain = agent.and_then(|p| p.session_id.as_deref());
    let dirty = !slots::uncommitted(&tree)?.is_empty();
    let closing = close_intent
        .as_ref()
        .is_some_and(|intent| window::close_intent_matches(intent, &token, name, &record));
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
        closing,
    };
    let standing = generated::peer_stand(&facts, seen["retiring"] == true);
    let (pre_take, pre_limit) =
        super::super::super::limit_peer::peer_pre_take(&seen, key.exists(), facts.rested, agent);
    let mut act = generated::standing_act(standing);
    let limit_note = if act == generated::Act::Release {
        None
    } else {
        super::super::super::limit_peer::peer_check(
            &record, agent, &facts, &seen, pre_take, name, &token, &files, base, endpoint, &key,
        )?
    };
    if pre_limit {
        act = generated::Act::Look;
    }
    let mut says = super::super::super::limit_recovery::note_says(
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
    match (act, pane_id, certain) {
        (generated::Act::Register, _, Some(session)) => {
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
                keep(store, name, reply["key"].as_str().unwrap_or_default())?;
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
                    let summary = super::super::super::exit_summary::peer_exit_summary(
                        name, pane_id, &reason,
                    );
                    says = format!("Look: {summary}");
                }
            }
        }
        (generated::Act::Close, Some(pane_id), _) => {
            if !overlord::sessions(base)?.iter().any(|p| here(&p)) {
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
                match super::super::super::limit_recovery::release_guard(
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
