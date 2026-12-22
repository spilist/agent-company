use super::{
    super::{Result, types::QuestionView},
    action_check,
};
use crate::{decisions, storage};
use ac_agents::{Agent, Hook};
use serde_json::{Value, json};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

pub const COMMANDER_ACTION_THRESHOLD: f64 = 0.25;
pub const COMMANDER_ACTION_JUDGE: &str = "Does the assistant turn contain a direct instruction, request, or choice for the commander (the human operator) that is not already covered by the open commander questions on the board? Count requests for the commander to perform an external action (console setting, login, key registration, deployment) or make a reserved choice. Do not count status reports, explanations, or decisions the assistant (main) made or will make itself, including routine review and installation decisions. If a matching open question exists for an action, it must include explicit structured steps and an option exactly '했다'; otherwise count it as not covered. Return true only if the commander must act or choose and no listed open question already covers it.";
const TURN_BYTES: usize = 16000;
const QUESTION_BYTES: usize = 8000;
const INPUT_BYTES: usize = 30000;
const BODY_BYTES: usize = 800;
const STEP_BYTES: usize = 500;
const OPTION_BYTES: usize = 250;
const GROUND_BYTES: usize = 400;
const CARD_BYTES: usize = 2400;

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

fn question_line(index: usize, view: &QuestionView, cap: usize) -> (String, bool) {
    let q = &view.question;
    let raw_steps = q.steps.join(" | ");
    let raw_options = q.options.join(" | ");
    let steps = fit(&raw_steps, STEP_BYTES);
    let options = fit(&raw_options, OPTION_BYTES);
    let body = fit(&q.body, BODY_BYTES);
    let grounds = fit(&q.grounds, GROUND_BYTES);
    let truncated = steps.len() < raw_steps.len()
        || options.len() < raw_options.len()
        || body.len() < q.body.len()
        || grounds.len() < q.grounds.len();
    let line = format!(
        "{index}. id={}\nsteps={steps}\noptions={options}\nbody={body}\ngrounds={grounds}\n",
        q.id
    );
    if line.len() <= cap {
        (line, truncated)
    } else {
        (fit(&line, cap), true)
    }
}

/// `total` counts every open question; `open` holds those that may be sent.
fn judge_input(text: &str, open: &[&QuestionView], total: usize) -> (String, String, bool) {
    let mut every_question = String::new();
    for (index, view) in open.iter().enumerate() {
        let line = format!(
            "{index}. id={} body={}\nsteps={}\noptions={}\ngrounds={}\n",
            view.question.id,
            view.question.body,
            view.question.steps.join(" | "),
            view.question.options.join(" | "),
            view.question.grounds
        );
        every_question.push_str(&line);
    }
    let turn = fit_tail(text, TURN_BYTES);
    let order = action_check::relevance_order(open, &turn);
    let mut questions = String::new();
    let mut shown = 0usize;
    let mut truncated = false;
    for index in order {
        let remaining = QUESTION_BYTES.saturating_sub(questions.len());
        if remaining < 128 {
            break;
        }
        let (line, cut) = question_line(index, open[index], remaining.min(CARD_BYTES));
        if line.is_empty() {
            break;
        }
        questions.push_str(&line);
        shown += 1;
        truncated |= cut;
    }
    let omitted = total - shown;
    let complete = omitted == 0 && !truncated;
    let (header, note) = if complete {
        (
            format!("OPEN COMMANDER QUESTIONS ON BOARD (all {total} shown):\n"),
            String::new(),
        )
    } else {
        (
            format!(
                "OPEN COMMANDER QUESTIONS ON BOARD (showing {shown} of {total}; omitted or truncated coverage is unknown, not absent):\n"
            ),
            "\nNOTE: some open commander questions were omitted or truncated from this list; their coverage is unknown, not absent.\n".to_owned(),
        )
    };
    let combined = format!("ASSISTANT TURN:\n{turn}\n\n{header}{questions}{note}");
    let complete = complete && combined.len() <= INPUT_BYTES;
    (
        fit(&combined, INPUT_BYTES),
        format!("{text}\n{every_question}"),
        complete,
    )
}

pub fn commander_action(
    root: &Path,
    actor: &str,
    text: &str,
    began: &str,
    rejected_board: Option<&str>,
) -> Result<Value> {
    let Some(since) = decisions::sending_since().filter(|on| decisions::written_after(began, *on))
    else {
        return Ok(json!({"required": false}));
    };
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::super::store::schema(&tx)?;
    if super::super::lifecycle::main_session(&tx)?.as_deref() != Some(actor) {
        return Ok(json!({"required": false}));
    }
    let open = action_check::open_questions(&tx)?;
    let board = storage::digest(&serde_json::to_vec(&open)?);
    let rejected = rejected_board == Some(board.as_str());
    let sendable: Vec<_> = open
        .iter()
        .filter(|view| decisions::written_after(&view.question.recorded_at, since))
        .collect();
    let (input, full, board_complete) = judge_input(text, &sendable, open.len());
    let seen_turn = fit_tail(text, TURN_BYTES);
    let omitted_len = text.len() - seen_turn.len();
    let turn_complete = omitted_len == 0;
    let hidden_uncovered = if turn_complete {
        None
    } else {
        action_check::uncovered(&open, &text[..omitted_len])
    };
    let complete = board_complete && turn_complete;
    let screen_ok = decisions::screen(&Value::String(full)).is_ok();
    let probability = if screen_ok && !rejected {
        decisions::predicate(
            &Value::String(input),
            began,
            "commander_action_unasked",
            COMMANDER_ACTION_JUDGE,
        )
        .ok()
    } else {
        None
    };
    let structural = action_check::structural_mismatch(&open, text);
    let uncovered = action_check::uncovered(&open, text);
    let covered = action_check::all_covered(&open, text);
    let high = probability.is_some_and(|value| value >= COMMANDER_ACTION_THRESHOLD);
    let required = if rejected {
        true
    } else if high {
        structural.is_some() || complete || !covered
    } else if probability.is_none() {
        structural.is_some() || uncovered.is_some()
    } else {
        structural.is_some() || hidden_uncovered.is_some()
    };
    if !required {
        return Ok(json!({"required": false, "probability": probability}));
    }
    let (kind, raw_segment) = match &structural {
        Some(detail) => (
            detail["kind"].as_str().unwrap_or("action").to_owned(),
            detail["segment"].as_str().unwrap_or_default().to_owned(),
        ),
        None => action_check::detail(text, &open),
    };
    let segment = if screen_ok && decisions::screen(&Value::String(raw_segment.clone())).is_ok() {
        raw_segment.chars().take(160).collect()
    } else {
        "commander request withheld by the vault boundary".to_owned()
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
        "probability": probability, "thread": thread, "local": probability.is_none(),
        "partial": !complete, "board": board
    }))
}

pub(super) fn final_message(
    agent: &dyn Agent,
    hook: &Hook,
) -> std::result::Result<Option<crate::conversations::LastTurn>, String> {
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
    crate::conversations::last_turn(agent, &path, REJECTION).map_err(|error| error.to_string())
}

/// Opens every block of this check, so the transcript shows which text it rejected.
const REJECTION: &str = "This turn tells the commander to act or choose";

pub(super) fn block_reason(response: &Value) -> Option<String> {
    let action = response["commander_action"].as_object()?;
    if action.get("required")? != true {
        return None;
    }
    let thread = action["thread"].as_str().unwrap_or("THREAD");
    let kind = action["kind"].as_str().unwrap_or("action");
    let excerpt = action["segment"].as_str().unwrap_or("");
    let hint = if kind == "choice" {
        format!("ac workspace ask {thread} \"...\" --alongside --option OPTION_A --option OPTION_B")
    } else {
        format!(
            "ac workspace ask {thread} \"...\" --alongside --option 했다 --option 나중에 --step \"exact step\""
        )
    };
    Some(format!(
        "{REJECTION} ({kind}: {excerpt}) but no matching open commander question is on the board. Open it with `{hint}` before ending the turn. If the commander has nothing to do, end with a message that says so; only text after this notice is checked again."
    ))
}

/// Remembers the text the judge rejected, so an unchanged text is not sent again.
pub(super) struct Rejected {
    file: std::fs::File,
    text: String,
    board: Option<String>,
}

impl Rejected {
    pub(super) fn load(session: &str, text: &str) -> Option<Self> {
        let mut file = super::hook::reply_file("reply-action-stop", session)?;
        file.lock().ok()?;
        let mut old = String::new();
        file.read_to_string(&mut old).ok()?;
        let text = storage::digest(text.as_bytes());
        let board = old
            .trim()
            .split_once(' ')
            .filter(|(last, _)| *last == text)
            .map(|(_, board)| board.to_owned());
        Some(Self { file, text, board })
    }
    pub(super) fn board(&self) -> Option<&str> {
        self.board.as_deref()
    }
    pub(super) fn record(mut self, action: &Value) {
        if let (Some(board), true) = (action["board"].as_str(), action["probability"].is_number())
            && self.file.rewind().is_ok()
            && self.file.set_len(0).is_ok()
        {
            let _ = writeln!(self.file, "{} {board}", self.text);
        }
    }
}
