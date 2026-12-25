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

/// Whether this built-in adapter has a screen-based composer check for guarded typing.
pub(crate) fn typed_input(agent: Agent) -> bool {
    prompt(agent).is_some() || agent == Agent::Pi
}

/// Whether `agent`'s input is clear on `screen`, an ANSI capture of its pane: the cursor
/// rests right after the prompt marker that begins its row, with nothing behind it but a
/// dim placeholder. Anything else is not clear: text typed there joins an unsent draft
/// or goes to a menu or a dialog. `None` when the agent's input row is not known.
pub(crate) fn input_clear(agent: Agent, screen: &Screen) -> Option<bool> {
    if agent == Agent::Pi {
        if !screen.cursor.visible || !screen.mode.is_empty() || screen.cursor.x != 0 || screen.cursor.y == 0 {
            return Some(false);
        }
        let current = row_cells(&screen.text, screen.cursor.y);
        if !current.iter().all(|(c, _)| c.is_whitespace()) {
            return Some(false);
        }
        let edge = |y: u32| -> Option<usize> {
            let row = row_cells(&screen.text, y);
            (row.len() >= 8 && row.iter().all(|(c, _)| *c == '─')).then_some(row.len())
        };
        let matches = edge(screen.cursor.y - 1)
            .zip(edge(screen.cursor.y + 1))
            .is_some_and(|(above, below)| above == below);
        let footer: String = row_cells(&screen.text, screen.cursor.y + 3)
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        let directory: String = row_cells(&screen.text, screen.cursor.y + 2)
            .into_iter()
            .map(|(c, _)| c)
            .collect();
        let fields: Vec<_> = footer.split_whitespace().collect();
        let model = fields
            .iter()
            .rposition(|field| field.contains('/') && field.ends_with(char::is_alphanumeric));
        let context = fields
            .iter()
            .position(|field| field.contains("%/1.0M"));
        let stats = context.zip(model).is_some_and(|(context, model)| {
            model + 1 == fields.len()
                && ((context + 1 == model) || (context + 2 == model && fields[context + 1] == "(auto)"))
        });
        return Some(
            matches
                && (directory.starts_with('~') || directory.starts_with('/'))
                && stats,
        );
    }
    let prompt = prompt(agent)?;
    let cells = row_cells(&screen.text, screen.cursor.y);
    let [(marker, _), (gap, _), rest @ ..] = cells.as_slice() else {
        return Some(false);
    };
    Some((*marker, *gap) == prompt && screen.cursor.x == 2 && rest.iter().all(|(c, dim)| *dim || c.is_whitespace()))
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
    fn muse_rejects_bright_hint_text_even_at_the_start_of_the_draft() {
        let clear = |s, x| input_clear(Agent::Muse, &screen(&[s], x, 0));
        let hint = "❯ Type @ to search and insert workspace file paths";
        assert_eq!(clear(hint, 2), Some(false));
        assert_eq!(
            clear("❯ \x1b[2mType @ to search and insert workspace file paths", 2),
            Some(true)
        );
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
        for agent in [Agent::Agy] {
            assert_eq!(input_clear(agent, &screen(&["", CODEX_EMPTY, ""], 2, 1)), None);
        }
    }

    #[test]
    fn pi_requires_an_empty_composer_between_equal_rules() {
        let directory = "~/.cache/agent-company/slots/3/tree (worker)";
        let footer = "0.0%/1.0M (auto) deepseek/deepseek-v4.1-flash-eco";
        let rows = [RULE, "", RULE, directory, footer];
        assert_eq!(input_clear(Agent::Pi, &screen(&rows, 0, 1)), Some(true));
        let santa = footer.replace("-eco", "-santa");
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, directory, &santa], 0, 1)), Some(true));
        let used = "↑1.2k ↓300 2.1%/1.0M (auto) deepseek/deepseek-v4.1-flash-eco";
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, directory, used], 0, 1)), Some(true));
        let provider = "2.1%/1.0M (auto) (other-provider) deepseek/deepseek-v4.1-flash-eco";
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, directory, provider], 0, 1)), Some(false));
        let routed = "2.1%/1.0M (auto) deepseek/deepseek-v4.1-flash-eco → other/model";
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, directory, routed], 0, 1)), Some(false));
        assert_eq!(input_clear(Agent::Pi, &screen(&rows, 1, 1)), Some(false));
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "draft", RULE, directory, footer], 0, 1)), Some(false));
        assert_eq!(input_clear(Agent::Pi, &screen(&["menu", "", RULE, directory, footer], 0, 1)), Some(false));
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "draft", RULE, directory, footer], 5, 1)), Some(false));
        assert_eq!(input_clear(Agent::Pi, &screen(&["───", "", "────", directory, footer], 0, 1)), Some(false));
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, "not a directory", footer], 0, 1)), Some(false));
        let suffix = ["deepseek/deepseek-v4.1-flash-eco", "-other /1.0M"].concat();
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, directory, &suffix], 0, 1)), Some(false));
        let truncated = "0.0%/1.0M (auto)   deepseek/deepseek-v4.1-flash-";
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, directory, truncated], 0, 1)), Some(false));
        let mut narrow = screen(&[RULE, "", RULE, directory, truncated], 0, 1);
        narrow.width = 40;
        assert_eq!(input_clear(Agent::Pi, &narrow), Some(false));
        let mut hidden = screen(&[RULE, "", RULE, directory, footer], 0, 1);
        hidden.cursor.visible = false;
        assert_eq!(input_clear(Agent::Pi, &hidden), Some(false));
        let mut menu = screen(&[RULE, "", RULE, directory, footer], 0, 1);
        menu.mode = "copy".into();
        assert_eq!(input_clear(Agent::Pi, &menu), Some(false));
        assert_eq!(input_clear(Agent::Pi, &screen(&[RULE, "", RULE, "dialog controls"], 0, 1)), Some(false));
        let dim = [RULE, "draft", RULE, directory, footer];
        assert_eq!(input_clear(Agent::Pi, &screen(&dim, 0, 1)), Some(false));
    }
}
