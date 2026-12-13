//! A live operator chooses the action. No workspace delivery poll calls this path.
use super::{Result, base, overlord};
use ac_agents::worker::worker;
use serde_json::{Value, json};
use std::io::{self, IsTerminal, Write};

fn target(base: &str, host: &str, cwd: &str, session: &str) -> Result<overlord::Pane> {
    if host.is_empty() || session.is_empty() || cwd.is_empty() || overlord::host(base)? != host {
        return Err("Expected host, working directory and session required".into());
    }
    let mut matches = overlord::sessions(base)?
        .into_iter()
        .filter(|p| p.session_id.as_deref() == Some(session));
    let (Some(p), None) = (matches.next(), matches.next()) else {
        return Err("The session must identify exactly one pane on this host".into());
    };
    if p.cwd != cwd || p.state_approx || p.state != "working" || p.pending_questions != 0 {
        return Err(
            "Expected a working agent in that directory with no question or uncertainty".into(),
        );
    }
    Ok(p)
}

pub(super) fn run(host: &str, cwd: &str, session: &str, intent: &str) -> Result<Value> {
    let base = base()?;
    let p = target(&base, host, cwd, session)?;
    let keys = worker(&p.agent)
        .and_then(|w| match intent {
            "queue" => w.shortcuts.queue,
            "steer" => w.shortcuts.steer,
            _ => None,
        })
        .ok_or("No qualified shortcut for this action on this CLI")?;
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("A live terminal is required to review the draft and queue".into());
    }
    eprintln!("{host:?} {cwd:?} {:?} {:?} {session:?}", p.pane, p.agent);
    eprint!(
        "Inspect the live pane. Check the draft, any queued inputs affected, and the binding {}. Type {intent} to send that shortcut only: ",
        json!(keys)
    );
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if answer.trim() != intent {
        return Err("Canceled without sending".into());
    }
    let now = target(&base, host, cwd, session)?;
    if (
        p.pane.as_str(),
        &p.agent,
        p.pid,
        p.started,
        &p.latest_request,
    ) != (
        now.pane.as_str(),
        &now.agent,
        now.pid,
        now.started,
        &now.latest_request,
    ) {
        return Err("Target changed during inspection".into());
    }
    overlord::shortcut(&base, &p.pane, session, keys.bytes())?;
    Ok(
        json!({"host":host,"cwd":cwd,"session":session,"pane":p.pane,"agent":p.agent,
        "intent":intent,"shortcut":keys,"status":"shortcut_sent","receipt":"unknown"}),
    )
}
