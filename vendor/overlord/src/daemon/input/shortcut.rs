//! One operator-reviewed binding. Older daemons reject this route outright.
use super::bindings::{Shortcut as Binding, shortcuts};
use super::{Http, PREFIX_TTL, Request, Resp, Session, err, json, json_resp, lock, tmux, with_mutation};
use serde::Deserialize;
use std::time::Instant;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shortcut {
    host: String,
    pane: String,
    session_id: String,
    agent: String,
    cwd: String,
    pid: i32,
    started: Option<u64>,
    latest_request: Option<String>,
    intent: String,
    binding: Binding,
}

impl Shortcut {
    fn matches(&self, sessions: &[Session], prefix: Option<&Instant>) -> bool {
        if self.session_id.is_empty() || prefix.is_some_and(|at| at.elapsed() < PREFIX_TTL) {
            return false;
        }
        let mut matches = sessions
            .iter()
            .filter(|s| s.state.as_ref().and_then(|st| st.session_id.as_ref()) == Some(&self.session_id));
        let (Some(s), None) = (matches.next(), matches.next()) else {
            return false;
        };
        s.pane.id == self.pane
            && s.cwd == self.cwd
            && s.pid == self.pid
            && s.started == self.started
            && s.latest_request == self.latest_request
            && s.agent.map(crate::procs::Agent::as_str).or(s.ext_agent.as_deref()) == Some(self.agent.as_str())
            && s.state.as_ref().is_some_and(|st| !st.approx && st.kind == "working")
            && s.pending_questions == 0
    }
}

impl Http {
    pub(in crate::daemon) fn api_shortcut(&self, req: &mut Request) -> Resp {
        with_mutation(req, 64 * 1024, |k: Shortcut| {
            if k.host != self.cfg.name
                || !self.is_known_pane(&k.pane)
                || shortcuts(&k.agent).action(&k.intent) != Some(k.binding)
            {
                return err(409, "invalid shortcut or target");
            }
            let _input = lock(&self.input);
            let sessions = self.scan_for_guard(&k.pane, None);
            if !k.matches(&sessions, lock(&self.prefix).get(&k.pane))
                || !tmux::screen_info(&k.pane).is_ok_and(|info| info.mode.is_empty())
            {
                return err(409, "working target changed, is ambiguous or has pending input");
            }
            match tmux::send_bytes(&k.pane, k.binding.bytes().as_bytes()) {
                Ok(()) => {
                    crate::live::invalidate(&k.pane);
                    json_resp(200, &json!({"ok":true}))
                }
                Err(e) => err(400, &e),
            }
        })
    }
}

#[test]
fn a_question_or_prefix_after_review_stops_the_shortcut() {
    let mut agent = crate::daemon::tests::test_session("%1", Some(crate::procs::Agent::Claude), Some("working"), 10);
    agent.state.as_mut().unwrap().session_id = Some("abc".into());
    let key: Shortcut = serde_json::from_value(json!({
        "host":"fixture","pane":"%1","cwd":"/tmp","session_id":"abc","agent":"claude","pid":1,"intent":"queue","binding":"Enter"
    }))
    .unwrap();
    let mut sessions = [agent];
    assert!(key.matches(&sessions, None));
    assert!(!key.matches(&sessions, Some(&Instant::now())));
    sessions[0].pending_questions = 1;
    assert!(!key.matches(&sessions, None));
}
