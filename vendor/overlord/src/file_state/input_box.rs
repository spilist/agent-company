//! Whether an agent's input box is clear, read from the pane's screen. Each agent
//! draws its own input row, so what a screen means is decided here, per agent.

use crate::procs::Agent;
use crate::tmux::Screen;

/// The marker that begins the agent's input row and the gap that follows it, for the
/// agents whose input row is known.
fn prompt(agent: Agent) -> Option<(char, char)> {
    match agent {
        Agent::Claude => Some(('❯', '\u{a0}')),
        Agent::Codex => Some(('›', ' ')),
        Agent::Muse => Some(('❯', ' ')),
        Agent::Agy | Agent::Pi | Agent::OpenCode => None,
    }
}

mod row;
use row::row_cells;

// Muse also draws rotating hints at full brightness. Accept only the complete
// hint with the cursor at the beginning of the input.
fn muse_hint(rest: &[(char, bool)]) -> bool {
    const HINTS: &[&str] = &[
        "Type @ to search and insert workspace file paths",
        "Start a message with ! to run a shell command yourself",
        "Paste an image with Ctrl+V — file paths and URLs work too",
        "Press Alt+V to dictate instead of typing",
        "Tab queues or steers while a run is active",
        "Press ? on an empty composer to see keyboard shortcuts",
        "Press Ctrl+O to expand collapsed tool output",
        "/side asks a quick question without touching this thread",
        "/goal pins a session objective with a progress bar",
        "/resume reopens a past session (--last for the latest)",
        "Ask to 'use a workflow' to fan out parallel agents on big tasks",
        "Say 'use a workflow' to fan out agents on big tasks",
        "Ask to monitor a running build or log and get pinged on changes",
        "/agent opens the subagent command center",
        "/tasks shows workflows, subagents and terminals in one place",
        "/loop 10m <prompt> schedules a recurring prompt",
        "Ctrl+B sends the selected task to the background queue",
        "/skills browses ready-made skills for repeatable procedures",
        "/plugins marketplace installs new commands and skills",
        "/effort adjusts reasoning depth vs speed",
        "/usage shows this session's token usage",
        "/export saves the conversation to a text file",
    ];
    let text: String = rest.iter().filter(|(_, dim)| !dim).map(|(c, _)| c).collect();
    let normalized = text.trim().to_ascii_lowercase().replace("ctrl+alt(option)+b", "ctrl+b");
    HINTS.iter().any(|h| h.eq_ignore_ascii_case(&normalized))
}

/// Whether `agent`'s input is clear on `screen`, an ANSI capture of its pane: the cursor
/// rests right after the prompt marker that begins its row, with nothing behind it but a
/// dim placeholder. Anything else is not clear: text typed there joins an unsent draft
/// or goes to a menu or a dialog. `None` when the agent's input row is not known.
pub(crate) fn input_clear(agent: Agent, screen: &Screen) -> Option<bool> {
    let prompt = prompt(agent)?;
    let cells = row_cells(&screen.text, screen.cursor.y);
    let [(marker, _), (gap, _), rest @ ..] = cells.as_slice() else {
        return Some(false);
    };
    Some(
        (*marker, *gap) == prompt
            && screen.cursor.x == 2
            && (rest.iter().all(|(c, dim)| *dim || c.is_whitespace()) || (agent == Agent::Muse && muse_hint(rest))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmux::Cursor;

    fn screen(rows: &[&str], x: u32, y: u32) -> Screen {
        Screen {
            cursor: Cursor { x, y, visible: true },
            text: rows.join("\n"),
            width: 80,
            height: rows.len() as u32,
            mouse: false,
            mode: String::new(),
        }
    }

    #[test]
    fn muse_accepts_a_hint_only_at_the_prompt_and_refuses_drafts() {
        let clear = |s, x| input_clear(Agent::Muse, &screen(&[s], x, 0));
        let hint = "❯ ctrl+alt(option)+b sends the selected task to the background queue";
        assert_eq!(clear(hint, 2), Some(true));
        assert_eq!(clear(hint, 4), Some(false));
        assert_eq!(clear("❯ My draft", 2), Some(false));
        assert_eq!(clear("❯ ", 2), Some(true));
        assert_eq!(input_clear(Agent::OpenCode, &screen(&["❯ "], 2, 0)), None);
    }

    const RULE: &str = "\x1b[37m────────\x1b[39m";
    const CODEX_EMPTY: &str =
        "\x1b[1m›\x1b[0m\x1b[39m\x1b[49m \x1b[2mAsk Codex to do anything\x1b[0m\x1b[39m\x1b[49m   ";
    const CLAUDE_EMPTY: &str = "\x1b[39m❯\u{a0}\x1b[2mTry \"how do I log an error?\"\x1b[0m\x1b[39m\x1b[49m   ";

    #[test]
    fn an_input_box_with_only_a_placeholder_is_clear() {
        let codex = |rows: &[&str], x, y| input_clear(Agent::Codex, &screen(rows, x, y));
        let claude = |rows: &[&str], x, y| input_clear(Agent::Claude, &screen(rows, x, y));
        assert_eq!(codex(&["• Done.", "", CODEX_EMPTY, ""], 2, 2), Some(true));
        assert_eq!(claude(&[RULE, CLAUDE_EMPTY, RULE], 2, 1), Some(true));
        assert_eq!(claude(&[RULE, "❯\u{a0}      ", RULE], 2, 1), Some(true));
        // The placeholder's dimness was set on the row above; a colour number is not dimness.
        assert_eq!(codex(&["\x1b[38;5;2mok\x1b[0m\x1b[2m", "› hint"], 2, 1), Some(true));
        // Another agent's prompt is not this agent's input row.
        assert_eq!(codex(&[RULE, CLAUDE_EMPTY, RULE], 2, 1), Some(false));
        assert_eq!(claude(&["", CODEX_EMPTY, ""], 2, 1), Some(false));
    }

    #[test]
    fn a_draft_or_another_cursor_row_is_not_a_clear_input() {
        let codex = |rows: &[&str], x, y| input_clear(Agent::Codex, &screen(rows, x, y));
        let claude = |rows: &[&str], x, y| input_clear(Agent::Claude, &screen(rows, x, y));
        let codex_draft = "\x1b[1m›\x1b[0m\x1b[39m\x1b[49m HUMAN-DRAFT      ";
        let claude_draft = "\x1b[39m❯\u{a0}HUMAN-DRAFT      ";
        for x in [13, 2] {
            // The cursor at the end of the draft, or moved back to its start.
            assert_eq!(codex(&["", codex_draft, ""], x, 1), Some(false), "codex {x}");
            assert_eq!(claude(&[RULE, claude_draft, RULE], x, 1), Some(false), "claude {x}");
        }
        // The cursor is elsewhere: a menu, a dialog, a shell prompt, an empty row.
        assert_eq!(codex(&[CODEX_EMPTY, "  Press enter to confirm"], 24, 1), Some(false));
        assert_eq!(codex(&["› 1. Yes, proceed (y)", "  2. No"], 2, 0), Some(false));
        assert_eq!(codex(&["\x1b[38;5;2m$ \x1b[0mls"], 2, 0), Some(false));
        assert_eq!(claude(&["! \x1b[2mbash mode\x1b[0m"], 2, 0), Some(false));
        assert_eq!(claude(&[CLAUDE_EMPTY, ""], 0, 1), Some(false));
        // A colour number 2 after `38;5` does not make plain text a placeholder.
        assert_eq!(codex(&["› \x1b[38;5;2mgreen draft\x1b[0m"], 2, 0), Some(false));
    }

    #[test]
    fn an_agent_whose_input_row_is_not_known_reports_nothing() {
        for agent in [Agent::Agy, Agent::Pi] {
            assert_eq!(input_clear(agent, &screen(&["", CODEX_EMPTY, ""], 2, 1)), None);
        }
    }
}
