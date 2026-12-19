use super::hook::{action_stop_limit, reset_action_stop};
use super::{
    super::{Result, types::QuestionView},
    action_check,
};
use crate::storage;
use ac_agents::{Agent, Hook, Moment};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const COMMANDER_ACTION_THRESHOLD: f64 = 0.25;
pub const COMMANDER_ACTION_JUDGE: &str = "Does the assistant turn contain a direct instruction, request, or choice for the commander (the human operator) that is not already covered by the open commander questions on the board? Count requests for the commander to perform an external action (console setting, login, key registration, deployment) or make a reserved choice. Do not count status reports, explanations, or decisions the assistant (main) made or will make itself, including routine review and installation decisions. If a matching open question exists for an action, it must include explicit structured steps and an option exactly '했다'; otherwise count it as not covered. Return true only if the commander must act or choose and no listed open question already covers it.";
const TURN_BYTES: usize = 16000;
const QUESTION_BYTES: usize = 8000;
const INPUT_BYTES: usize = 30000;

fn fit(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn fit_tail(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

/// The judge input and the same material before any cut, so the vault screen sees whole values.
fn judge_input(text: &str, open: &[QuestionView]) -> (String, String) {
    let mut questions = String::new();
    let mut every_question = String::new();
    for (index, view) in open.iter().enumerate() {
        let q = &view.question;
        let line = format!(
            "{index}. id={} body={}\nsteps={}\noptions={}\ngrounds={}\n",
            q.id,
            q.body,
            q.steps.join(" | "),
            q.options.join(" | "),
            q.grounds
        );
        every_question.push_str(&line);
        if questions.len() < QUESTION_BYTES {
            questions.push_str(&line);
        }
    }
    let input = format!(
        "ASSISTANT TURN:\n{}\n\nOPEN COMMANDER QUESTIONS ON BOARD:\n{}",
        fit_tail(text, TURN_BYTES),
        fit(&questions, QUESTION_BYTES)
    );
    (
        fit(&input, INPUT_BYTES),
        format!("{text}\n{every_question}"),
    )
}

pub fn commander_action(root: &Path, actor: &str, text: &str) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::super::store::schema(&tx)?;
    if super::super::lifecycle::main_session(&tx)?.as_deref() != Some(actor) {
        return Ok(json!({"required": false}));
    }
    let open = action_check::open_questions(&tx)?;
    let (input, full) = judge_input(text, &open);
    // Any failure of the outside judge (withheld, timeout, HTTP error, refusal, bad shape) leaves the
    // local structural rule to decide; a down service must never switch the check off.
    let probability = crate::decisions::screen(&Value::String(full))
        .and_then(|()| {
            crate::decisions::predicate(
                &Value::String(input),
                "commander_action_unasked",
                COMMANDER_ACTION_JUDGE,
            )
        })
        .ok();
    let structural = action_check::structural_mismatch(&open, text);
    if probability.is_none_or(|value| value < COMMANDER_ACTION_THRESHOLD) && structural.is_none() {
        return Ok(json!({"required": false, "probability": probability}));
    }
    let (kind, segment) = match &structural {
        Some(detail) => (
            detail["kind"].as_str().unwrap_or("action").to_owned(),
            detail["segment"].as_str().unwrap_or_default().to_owned(),
        ),
        None => action_check::detail(text, &open),
    };
    let thread = match super::super::duty::main_conversation(&tx)? {
        Some(thread) => Some(thread),
        None => tx
            .query_row(
                "SELECT id FROM workspace_threads WHERE session=?1 ORDER BY id LIMIT 1",
                [actor],
                |row| row.get(0),
            )
            .ok(),
    };
    Ok(json!({
        "required": true, "matched": false, "kind": kind, "segment": segment,
        "probability": probability, "thread": thread, "local": probability.is_none()
    }))
}

pub(super) fn final_message(
    _name: &str,
    agent: &dyn Agent,
    hook: &Hook,
) -> std::result::Result<Option<String>, String> {
    if hook.moment != Moment::Stop {
        return Ok(None);
    }
    let locate = || {
        let vars: ac_agents::Vars = std::env::vars_os().collect();
        agent.locate(&vars, &hook.session, None).path
    };
    let path = match &hook.transcript {
        Some(transcript) => {
            let path = PathBuf::from(transcript);
            if path.is_file() {
                Some(path)
            } else {
                Some(locate().unwrap_or(path))
            }
        }
        None => locate(),
    };
    let Some(path) = path else {
        return Ok(None);
    };
    if !path.is_file() {
        return Err("Transcript or rollout is unavailable".into());
    }
    crate::conversations::last_turn(agent, &path).map_err(|error| error.to_string())
}

pub(super) fn action_block(agent: &dyn Agent, hook: &Hook, response: &Value) -> Option<String> {
    let action = response["commander_action"].as_object()?;
    if let Some(error) = action.get("error").and_then(Value::as_str) {
        return Some(agent.render(
            hook.moment,
            Some(&format!("Commander action check skipped. {error}")),
            None,
        ));
    }
    if action["required"] != true || action["matched"] == true {
        reset_action_stop(&hook.session);
        return None;
    }
    let thread = action["thread"].as_str().unwrap_or("THREAD");
    let kind = action["kind"].as_str().unwrap_or("action");
    let excerpt = action["segment"].as_str().unwrap_or("");
    let hint = if kind == "choice" {
        format!("ac workspace ask {thread} \"...\" --option OPTION_A --option OPTION_B")
    } else {
        format!(
            "ac workspace ask {thread} \"...\" --option 했다 --option 나중에 --step \"exact step\""
        )
    };
    let reason = format!(
        "This turn tells the commander to act or choose ({kind}: {excerpt}) but no matching open commander question is on the board. Open it with `{hint}` before ending the turn."
    );
    if !action_stop_limit(&hook.session, "commander-action") {
        let warning = format!(
            "Commander action remains off the board ({kind}: {excerpt}); Stop limit reached."
        );
        return Some(agent.render(hook.moment, Some(&warning), None));
    }
    Some(format!("{}\n", json!({"decision":"block","reason":reason})))
}
