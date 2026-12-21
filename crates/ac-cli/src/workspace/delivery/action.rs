use super::{
    super::{Result, types::QuestionView},
    action_check,
};
use crate::storage;
use ac_agents::{Agent, Hook, Moment};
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

fn judge_input(text: &str, open: &[QuestionView]) -> (String, String, bool) {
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
    let total = open.len();
    let mut questions = String::new();
    let mut shown = 0usize;
    let mut truncated = false;
    for index in order {
        let remaining = QUESTION_BYTES.saturating_sub(questions.len());
        if remaining < 128 {
            break;
        }
        let (line, cut) = question_line(index, &open[index], remaining.min(CARD_BYTES));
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
    exhausted_board: Option<&str>,
) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    super::super::store::schema(&tx)?;
    if super::super::lifecycle::main_session(&tx)?.as_deref() != Some(actor) {
        return Ok(json!({"required": false}));
    }
    let open = action_check::open_questions(&tx)?;
    let board = storage::digest(&serde_json::to_vec(&open)?);
    let exhausted = exhausted_board == Some(board.as_str());
    if exhausted && text.trim() == RETRACTION {
        return Ok(json!({"required":false}));
    }
    let (input, full, board_complete) = judge_input(text, &open);
    let seen_turn = fit_tail(text, TURN_BYTES);
    let omitted_len = text.len() - seen_turn.len();
    let turn_complete = omitted_len == 0;
    let hidden_uncovered = if turn_complete {
        None
    } else {
        action_check::uncovered(&open, &text[..omitted_len])
    };
    let complete = board_complete && turn_complete;
    let screen_ok = crate::decisions::screen(&Value::String(full)).is_ok();
    let probability = if screen_ok && !exhausted {
        crate::decisions::predicate(
            &Value::String(input),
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
    let required = if exhausted {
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
    let segment =
        if screen_ok && crate::decisions::screen(&Value::String(raw_segment.clone())).is_ok() {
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
        "partial": !complete, "board":board, "exhausted":exhausted
    }))
}

pub(super) fn final_message(
    _name: &str,
    agent: &dyn Agent,
    hook: &Hook,
) -> std::result::Result<Option<crate::conversations::LastTurn>, String> {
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
    let reason = format!(
        "This turn tells the commander to act or choose ({kind}: {excerpt}) but no matching open commander question is on the board. Open it with `{hint}` before ending the turn."
    );
    let reason = if action["exhausted"] == true {
        format!(
            "{reason} The same request is still unresolved. If the instruction was mistaken, retract it by responding only with: {RETRACTION}"
        )
    } else {
        reason
    };
    Some(format!("{}\n", json!({"decision":"block","reason":reason})))
}

const RETRACTION: &str = "I withdraw the request. No commander action is needed.";

pub(super) struct Retry {
    file: std::fs::File,
    request: String,
    board: String,
    count: u8,
}

impl Retry {
    pub(super) fn load(session: &str, request: Option<&str>) -> Option<Self> {
        let mut file = super::hook::reply_file("reply-action-stop", session)?;
        file.lock().ok()?;
        let mut old = String::new();
        file.read_to_string(&mut old).ok()?;
        let mut parts = old.split_whitespace();
        let last = parts.next().unwrap_or("unknown");
        let request = request.unwrap_or(last);
        let board = parts.next().unwrap_or_default().to_owned();
        let count = if request == last {
            parts.next().and_then(|s| s.parse().ok()).unwrap_or(0)
        } else {
            0
        };
        Some(Self {
            file,
            request: request.into(),
            board,
            count,
        })
    }
    pub(super) fn exhausted(&self) -> Option<&str> {
        (self.count >= 3).then_some(&self.board)
    }
    pub(super) fn clear(self) {
        let _ = self.file.set_len(0);
    }
    pub(super) fn blocked(mut self, action: &Value) {
        let Some(board) = action["board"].as_str() else {
            return;
        };
        let count = if board == self.board {
            self.count.saturating_add(1).min(3)
        } else {
            1
        };
        if self.file.rewind().is_ok() && self.file.set_len(0).is_ok() {
            let _ = writeln!(self.file, "{} {board} {count}", self.request);
        }
    }
}
