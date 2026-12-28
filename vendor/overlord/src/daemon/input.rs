//! Keyboard and tmux prefix-command input handling (`/api/keys`).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;
use tiny_http::Request;

use super::Http;
use super::http_util::{Resp, err, json_resp, with_mutation};
use super::scan::Session;
use crate::fs_util::lock;
use crate::tmux;

mod bindings;
mod prompt;
mod refusal;
mod shortcut;
const PREFIX_TTL: Duration = Duration::from_secs(3);

/// Keys the dashboard may send (tmux key names). Digits/arrows answer TUI menus; BTab cycles modes.
const ALLOWED_KEYS: &[&str] = &[
    "Enter", "Escape", "C-c", "Up", "Down", "Left", "Right", "S-Up", "S-Down", "S-Left", "S-Right", "Home", "End",
    "PPage", "NPage", "BSpace", "DC", "C-a", "C-b", "C-d", "C-e", "C-f", "C-g", "C-h", "C-i", "C-j", "C-k", "C-l",
    "C-m", "C-n", "C-o", "C-p", "C-q", "C-r", "C-s", "C-t", "C-u", "C-v", "C-w", "C-x", "C-y", "C-z", "C-]", "C-\\",
    "C-^", "C-Space", "Tab", "BTab", "1", "2", "3", "4", "5", "6", "7", "8", "9",
];
/// Raw text becomes the arguments of one tmux command, so it stays short.
const MAX_RAW_BYTES: usize = 16 * 1024;
/// A paste goes through a tmux buffer instead. The dashboard refuses a longer one itself.
const MAX_PASTE_BYTES: usize = 1024 * 1024;
/// Room for a paste of that size once JSON has escaped its line breaks and quotes.
const MAX_BODY_BYTES: usize = 4 * MAX_PASTE_BYTES;

#[derive(Deserialize)]
struct KeysReq {
    pane: String,
    text: Option<String>,
    key: Option<String>,
    #[serde(default)]
    submit: bool,
    #[serde(default)]
    raw: bool,
    #[serde(default)]
    id: Option<String>,
    /// Send only while the pane still runs the agent session the caller means.
    #[serde(default)]
    expect_session_id: Option<String>,
    /// Send only while the agent in the pane waits for a new message with a clear input.
    #[serde(default)]
    expect_idle: bool,
    /// ac message delivery, not an exit key. Only an idle OpenCode session with the
    /// advertised prompt channel is sent through its HTTP API instead of the composer.
    #[serde(default)]
    delivery: bool,
    #[serde(default)]
    model: Option<ModelRef>,
    #[serde(default)]
    restore_model: Option<ModelRef>,
}

#[derive(Deserialize)]
struct ModelRef {
    #[serde(rename = "providerID")]
    provider_id: String,
    id: String,
}

struct PromptTarget {
    tui_pid: i32,
    session: String,
}

/// Whether `pane` runs an agent whose session is `expected`: after a CLI exits, its
/// pane is a shell that would execute whatever was meant for the agent. A session
/// attributed to the pane by a guess (`approx`) is not proof: a CLI that has written
/// no transcript yet is reported with the previous session of its directory.
pub(super) fn runs_session(sessions: &[Session], pane: &str, expected: &str) -> bool {
    sessions.iter().any(|s| {
        s.pane.id == pane
            && s.has_agent()
            && s.state
                .as_ref()
                .is_some_and(|state| !state.approx && state.session_id.as_deref() == Some(expected))
    })
}

/// Why a guarded session expectation fails: unknown or approximate pane state stays
/// transient, while a genuine different session is a definite mismatch.
pub(super) fn expected_session_refusal(
    sessions: &[Session],
    pane: &str,
    expected: &str,
) -> Option<&'static str> {
    if runs_session(sessions, pane, expected) {
        return None;
    }
    Some(match sessions.iter().find(|s| s.pane.id == pane && s.has_agent()) {
        Some(session) => match session.state.as_ref() {
            None => "agent state is unknown",
            Some(state) if state.approx => "agent state is a guess",
            Some(_) => "pane does not run the expected session",
        },
        None => "pane does not run the expected session",
    })
}

/// Why the agent in `pane` would not take input as a new message, if it would not:
/// A busy CLI may steer its current turn, queue a later turn or answer a prompt.
pub(super) fn idle_refusal(sessions: &[Session], pane: &str) -> Option<&'static str> {
    let Some(s) = sessions.iter().find(|s| s.pane.id == pane && s.has_agent()) else {
        return Some("pane does not run an agent");
    };
    match s.state.as_ref() {
        None => Some("agent state is unknown"),
        Some(state) if state.approx => Some("agent state is a guess"),
        Some(state) if state.kind != "idle" => Some("agent is not idle"),
        Some(_) if s.pending_questions > 0 => Some("agent waits for an answer"),
        Some(_) => None,
    }
}

/// Why input would not start a message of its own, given what the agent's adapter says
/// of its input (`Some(true)`: clear). An adapter that says nothing is refused like one
/// that reports a draft: the caller asked for a guarantee, and an agent nobody can vouch
/// for must not pass as if it had been checked.
pub(super) fn input_refusal(clear: Option<bool>) -> Option<&'static str> {
    match clear {
        Some(true) => None,
        Some(false) => Some(refusal::INPUT_NOT_CLEAR),
        None => Some("agent does not report whether its input is clear"),
    }
}

/// What the adapter of the agent in `pane` says of its input on `screen`. A built-in
/// adapter reads the screen here; an external one was handed it for this scan and
/// answered with its observation.
pub(super) fn reported_input(sessions: &[Session], pane: &str, screen: &tmux::Screen) -> Option<bool> {
    let session = sessions.iter().find(|s| s.pane.id == pane)?;
    match session.agent {
        Some(agent) => crate::file_state::input_clear(agent, screen),
        None => session.input_clear,
    }
}

fn remember(recent: &mut VecDeque<String>, id: &str) {
    if recent.len() == 256 {
        recent.pop_front();
    }
    recent.push_back(id.to_string());
}

/// An ac message delivery for an exact idle OpenCode session: no composer input is
/// touched, so the screen-based input-clear check is not applicable. Everything else
/// stays on the guarded keyboard path.
fn prompt_target(k: &KeysReq, sessions: &[Session], pane: &str) -> Option<PromptTarget> {
    if !k.delivery || !k.expect_idle || !k.submit || k.key.is_some() || k.raw {
        return None;
    }
    let text = k.text.as_deref().filter(|text| !text.is_empty())?;
    if text.len() > 16 * 1024 {
        return None;
    }
    let session = sessions
        .iter()
        .find(|session| session.pane.id == pane && session.agent == Some(crate::procs::Agent::OpenCode))?;
    let state = session.state.as_ref()?;
    let id = state.session_id.as_deref()?;
    (k.expect_session_id.as_deref() == Some(id)).then(|| PromptTarget {
        tui_pid: session.pid,
        session: id.to_owned(),
    })
}

/// `expect_idle`: the agent waits for a new message and holds no unsent draft a paste
/// would be joined to. Only the adapter interprets the screen.
pub(super) fn check_idle(sessions: &[Session], pane: &str, screen: &tmux::Screen) -> Result<(), (u16, String)> {
    if let Some(why) = idle_refusal(sessions, pane) {
        return Err((409, why.into()));
    }
    input_refusal(reported_input(sessions, pane, screen)).map_or(Ok(()), |why| Err((409, why.into())))
}

fn is_prefix_key(k: &KeysReq) -> bool {
    let bare_text = k.text.as_deref().is_none_or(str::is_empty);
    (k.key.as_deref() == Some("C-b") && bare_text)
        || (k.key.is_none() && k.raw && !k.submit && k.text.as_deref() == Some("\x02"))
}

fn prefix_cmd(k: &KeysReq) -> Option<&str> {
    let text = k.text.as_deref().filter(|t| !t.is_empty());
    match (text, k.key.as_deref()) {
        (Some(t), None) if !k.submit => Some(t),
        (None, Some(key)) => Some(key),
        _ => None,
    }
}

fn send_raw_with<F>(text: &str, mut send_part: F) -> Result<(), (bool, String)>
where
    F: FnMut(&[u8]) -> Result<(), String>,
{
    const PART: usize = 512;
    let mut rest = text;
    while !rest.is_empty() {
        let (part, after) = rest.split_at(rest.floor_char_boundary(PART));
        send_part(part.as_bytes()).map_err(|e| (rest.len() < text.len(), e))?;
        rest = after;
    }
    Ok(())
}

fn send_text(pane: &str, text: &str, raw: bool, submit: bool) -> (bool, Result<(), String>) {
    let res = if raw {
        send_raw_with(text, |bytes| tmux::send_bytes(pane, bytes))
    } else {
        tmux::paste(pane, text).map_err(|e| (false, e))
    };
    if let Err((mutated, e)) = res {
        return (mutated, Err(e));
    }
    if submit {
        std::thread::sleep(Duration::from_millis(150));
        if let Err(e) = tmux::send_key(pane, "Enter") {
            return (true, Err(e));
        }
    }
    (true, Ok(()))
}

impl Http {
    pub(super) fn api_keys(&self, req: &mut Request) -> Resp {
        with_mutation(req, MAX_BODY_BYTES, |k: KeysReq| {
            if !self.is_known_pane(&k.pane) {
                return err(404, "unknown pane");
            }
            match self.dispatch_keys(&k) {
                Ok(()) => json_resp(200, &json!({ "ok": true })),
                Err((code, e)) => err(code, &e),
            }
        })
    }

    /// With `expect_session_id` or `expect_idle`, re-detects the pane under the input
    /// lock and refuses input the named agent session would not receive, or would not
    /// receive as a new message.
    fn check_expectations(&self, k: &KeysReq) -> Result<Option<PromptTarget>, (u16, String)> {
        if k.expect_session_id.is_none() && !k.expect_idle {
            return Ok(None);
        }
        // Copy mode and its kin take the keys themselves instead of the agent.
        match tmux::screen_info(&k.pane) {
            Ok(info) if info.mode.is_empty() => {}
            Ok(_) => return Err((409, "pane is in a tmux mode".into())),
            Err(e) => return Err((409, e)),
        }
        // The screen is read once, and only when the input itself is in question.
        let screen = match k.expect_idle {
            true => Some(tmux::capture(&k.pane, 1, true).map_err(|e| (409, e))?),
            false => None,
        };
        let sessions = self.scan_for_guard(&k.pane, screen.as_ref());
        if let Some(expected) = k.expect_session_id.as_deref()
            && let Some(why) = expected_session_refusal(&sessions, &k.pane, expected)
        {
            return Err((409, why.into()));
        }
        if let Some(screen) = &screen {
            if let Some(target) = prompt_target(k, &sessions, &k.pane) {
                if let Some(why) = idle_refusal(&sessions, &k.pane) {
                    return Err((409, why.into()));
                }
                return Ok(Some(target));
            }
            if k.model.is_some() {
                return Err((409, "pane does not run the expected idle OpenCode session".into()));
            }
            check_idle(&sessions, &k.pane, screen)?;
        }
        if k.model.is_some() {
            return Err((409, "model switch requires an idle OpenCode session".into()));
        }
        Ok(None)
    }

    /// A scan no older than this request. An external adapter that answers from a
    /// cache is asked again for it, and is handed the screen it cannot read itself.
    fn scan_for_guard(&self, pane: &str, screen: Option<&tmux::Screen>) -> std::sync::Arc<Vec<Session>> {
        crate::ext::agent::expect_fresh(pane, screen);
        self.invalidate_scan();
        let sessions = self.cached_scan();
        crate::ext::agent::forget_fresh(pane);
        sessions
    }

    fn dispatch_keys(&self, k: &KeysReq) -> Result<(), (u16, String)> {
        let id = k.id.as_deref().filter(|id| !id.is_empty() && id.len() <= 80);
        let target = {
            let mut recent = lock(&self.input);
            if id.is_some_and(|id| recent.iter().any(|seen| seen == id)) {
                return Ok(());
            }
            if (k.model.is_some() || k.restore_model.is_some())
                && (!k.delivery
                    || !k.expect_idle
                    || k.expect_session_id.is_none()
                    || !k.submit
                    || k.key.is_some()
                    || k.raw)
            {
                return Err((400, "model switch requires an OpenCode prompt delivery".into()));
            }
            if k.restore_model.is_some() && k.model.is_none() {
                return Err((400, "model restoration requires a model switch".into()));
            }
            let target = self.check_expectations(k)?;
            if target.is_none() {
                let (mutated, res) = self.send(k);
                if mutated {
                    crate::live::invalidate(&k.pane);
                }
                if let Some(id) = id.filter(|_| mutated || res.is_ok()) {
                    remember(&mut recent, id);
                }
                return res.map_err(|e| (400, e));
            }
            target
        };
        let Some(target) = target else {
            return Ok(());
        };
        self.finish_prompt(k, id, &target)
    }

    /// The HTTP prompt runs outside the global input lock; its own idempotency key
    /// covers a duplicate request that arrives before the first finishes.
    fn finish_prompt(&self, k: &KeysReq, id: Option<&str>, target: &PromptTarget) -> Result<(), (u16, String)> {
        let (mutated, res) = self.send_prompt(k, target);
        if mutated {
            crate::live::invalidate(&k.pane);
        }
        if res.is_ok()
            && let Some(id) = id
        {
            let mut recent = lock(&self.input);
            remember(&mut recent, id);
        }
        res
    }

    fn send_prompt(&self, k: &KeysReq, target: &PromptTarget) -> (bool, Result<(), (u16, String)>) {
        let Some(text) = k.text.as_deref().filter(|text| !text.is_empty()) else {
            return (false, Err((400, "text required".into())));
        };
        if text.len() > 16 * 1024 {
            return (false, Err((400, "text too long".into())));
        }
        let Some(id) = k.id.as_deref().filter(|id| !id.is_empty() && id.len() <= 80) else {
            return (false, Err((400, "prompt delivery requires id".into())));
        };
        let model = k.model.as_ref().map(|m| (m.provider_id.as_str(), m.id.as_str()));
        let restore = k.restore_model.as_ref().map(|m| (m.provider_id.as_str(), m.id.as_str()));
        match prompt::deliver(target.tui_pid, &target.session, id, text, model, restore) {
            prompt::Outcome::Delivered => (true, Ok(())),
            prompt::Outcome::Refused(why) => (false, Err((409, why))),
            prompt::Outcome::Uncertain(why) => (false, Err((502, why))),
            prompt::Outcome::Partial(why) => (false, Err((409, why))),
        }
    }

    fn handle_prefix(&self, k: &KeysReq) -> Option<(bool, Result<(), String>)> {
        let had_prefix = {
            let mut map = lock(&self.prefix);
            map.remove(&k.pane).is_some_and(|at| at.elapsed() < PREFIX_TTL)
        };
        if is_prefix_key(k) {
            if had_prefix {
                return None;
            }
            lock(&self.prefix).insert(k.pane.clone(), Instant::now());
            return Some((false, Ok(())));
        }
        if !had_prefix {
            return None;
        }
        if let Some(res) = prefix_cmd(k).and_then(|cmd| crate::viewport::run_prefix_command(&k.pane, cmd)) {
            if res.is_ok() {
                self.invalidate_scan();
            }
            return Some((true, res));
        }
        let _ = tmux::send_key(&k.pane, "C-b");
        None
    }

    fn send(&self, k: &KeysReq) -> (bool, Result<(), String>) {
        let text = k.text.as_deref().filter(|t| !t.is_empty());
        let limit = if k.raw { MAX_RAW_BYTES } else { MAX_PASTE_BYTES };
        if text.is_some_and(|t| t.len() > limit) {
            return (false, Err("text too long".into()));
        }
        if k.key.as_deref().is_some_and(|key| !ALLOWED_KEYS.contains(&key)) {
            return (false, Err("key not allowed".into()));
        }
        if let Some(handled) = self.handle_prefix(k) {
            return handled;
        }
        let mut mutated = false;
        if let Some(text) = text {
            let (did_mutate, res) = send_text(&k.pane, text, k.raw, k.submit);
            mutated = did_mutate;
            if let Err(e) = res {
                return (mutated, Err(e));
            }
        }
        if let Some(key) = k.key.as_deref() {
            if let Err(e) = tmux::send_key(&k.pane, key) {
                return (mutated, Err(e));
            }
            mutated = true;
        }
        (mutated, Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::send_raw_with;

    #[test]
    fn send_raw_splits_utf8_and_reports_partial_mutation() {
        let text = format!("{}한글{}", "a".repeat(510), "b".repeat(512));
        let mut parts = Vec::new();
        send_raw_with(&text, |bytes| {
            let s = std::str::from_utf8(bytes).expect("chunk stays on UTF-8 boundary");
            assert!(bytes.len() <= 512);
            parts.push(s.to_owned());
            Ok(())
        })
        .unwrap();
        assert_eq!(parts.concat(), text);
        assert_eq!(parts[0].len(), 510);

        let err = send_raw_with(&text, |_| Err("first failed".into())).unwrap_err();
        assert_eq!(err, (false, "first failed".into()));

        let mut calls = 0;
        let err = send_raw_with(&text, |_| {
            calls += 1;
            if calls == 2 {
                Err("second failed".into())
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert_eq!(err, (true, "second failed".into()));
    }
}
