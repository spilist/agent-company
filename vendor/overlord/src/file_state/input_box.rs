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
pub(crate) fn input_clear(agent: Agent, screen: &Screen, pid: i32, state: Option<&super::State>) -> Option<bool> {
    if agent == Agent::Pi {
        let session = state.filter(|s| !s.approx).and_then(|s| s.session_id.as_deref());
        let bridge = super::sessions::pi_request(pid);
        let registration = bridge
            .as_ref()
            .and_then(|b| b.session_id.as_deref().map(|id| (id, b.editor)));
        return Some(pi_registered(screen, session, registration));
    }
    let prompt = prompt(agent)?;
    let cells = row_cells(&screen.text, screen.cursor.y);
    let [(marker, _), (gap, _), rest @ ..] = cells.as_slice() else {
        return Some(false);
    };
    Some((*marker, *gap) == prompt && screen.cursor.x == 2 && rest.iter().all(|(c, dim)| *dim || c.is_whitespace()))
}

fn pi_registered(screen: &Screen, session: Option<&str>, bridge: Option<(&str, Option<u64>)>) -> bool {
    let Some((id, version)) = bridge else { return false };
    if session != Some(id) {
        return false;
    }
    match version {
        None => pi_clear(screen, None),
        Some(1) => pi_clear(screen, Some(id)),
        Some(_) => false,
    }
}

fn pi_tag(session: &str) -> Option<String> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    if !session.split('-').map(str::len).eq([8, 4, 4, 4, 12]) {
        return None;
    }
    let digits = session.replace('-', "");
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(format!("AC ready {}", URL_SAFE_NO_PAD.encode(bytes)))
}

fn pi_clear(screen: &Screen, managed: Option<&str>) -> bool {
    if screen.width < 8
        || !screen.cursor.visible
        || !screen.mode.is_empty()
        || (managed.is_none() && screen.cursor.x != 0)
        || screen.cursor.y == 0
    {
        return false;
    }
    let current = row_cells(&screen.text, screen.cursor.y);
    if !current.iter().all(|(c, _)| c.is_whitespace()) {
        return false;
    }
    let edge = |y: u32| -> Option<usize> {
        let row = row_cells(&screen.text, y);
        (row.len() >= 8 && row.iter().all(|(c, _)| *c == '─')).then_some(row.len())
    };
    let matches = edge(screen.cursor.y - 1)
        .zip(edge(screen.cursor.y + 1))
        .is_some_and(|(above, below)| above == below && (managed.is_none() || above == screen.width as usize));
    if !matches {
        return false;
    }
    let row = |n| {
        row_cells(&screen.text, screen.cursor.y + n)
            .into_iter()
            .map(|(c, _)| c)
            .collect::<String>()
    };
    if let Some(id) = managed {
        let Some(tag) = pi_tag(id) else { return false };
        let first = row(2);
        if first.len() - first.trim_start_matches(' ').len() != screen.cursor.x as usize {
            return false;
        }
        let label = " ".repeat(screen.cursor.x as usize) + &tag;
        let mut next = 2;
        for expected in label.as_bytes().chunks(screen.width as usize) {
            if row(next).trim_end().as_bytes() != expected.trim_ascii_end() {
                return false;
            }
            next += 1;
        }
        return true;
    }
    let directory = row(2);
    if !directory.starts_with('~') && !directory.starts_with('/') {
        return false;
    }
    legacy_footer(&row(3), screen.width as usize)
}

fn legacy_footer(footer: &str, width: usize) -> bool {
    if footer.chars().count() >= width && footer.rsplit_once("   ").is_none_or(|(_, model)| model.contains(' ')) {
        return false;
    }
    let fields: Vec<_> = footer.split_whitespace().collect();
    let model = fields
        .iter()
        .rposition(|field| field.contains('/') && field.ends_with(char::is_alphanumeric));
    let context = fields.iter().position(|field| field.contains("%/1.0M"));
    context.zip(model).is_some_and(|(context, model)| {
        model + 1 == fields.len()
            && ((context + 1 == model) || (context + 2 == model && fields[context + 1] == "(auto)"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmux::Cursor;

    fn check(agent: Agent, screen: &Screen) -> Option<bool> {
        super::input_clear(agent, screen, 0, None)
    }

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
        let clear = |s, x| check(Agent::Muse, &screen(&[s], x, 0));
        let hint = "❯ Type @ to search and insert workspace file paths";
        assert_eq!(clear(hint, 2), Some(false));
        assert_eq!(
            clear("❯ \x1b[2mType @ to search and insert workspace file paths", 2),
            Some(true)
        );
        assert_eq!(clear(hint, 4), Some(false));
        assert_eq!(clear("❯ My draft", 2), Some(false));
        assert_eq!(clear("❯ ", 2), Some(true));
        assert_eq!(check(Agent::OpenCode, &screen(&["❯ "], 2, 0)), None);
    }

    const RULE: &str = "\x1b[37m────────\x1b[39m";
    const CODEX_EMPTY: &str =
        "\x1b[1m›\x1b[0m\x1b[39m\x1b[49m \x1b[2mAsk Codex to do anything\x1b[0m\x1b[39m\x1b[49m   ";
    const CLAUDE_EMPTY: &str = "\x1b[39m❯\u{a0}\x1b[2mTry \"how do I log an error?\"\x1b[0m\x1b[39m\x1b[49m   ";

    #[test]
    fn an_input_box_with_only_a_placeholder_is_clear() {
        let codex = |rows: &[&str], x, y| check(Agent::Codex, &screen(rows, x, y));
        let claude = |rows: &[&str], x, y| check(Agent::Claude, &screen(rows, x, y));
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
        let codex = |rows: &[&str], x, y| check(Agent::Codex, &screen(rows, x, y));
        let claude = |rows: &[&str], x, y| check(Agent::Claude, &screen(rows, x, y));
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
            assert_eq!(check(agent, &screen(&["", CODEX_EMPTY, ""], 2, 1)), None);
        }
    }

    #[test]
    fn managed_pi_reports_the_editor_even_when_the_footer_is_clipped() {
        let directory = "~/.cache/agent-company/slots/1/tree";
        let footer = "92.8%/1.0M (auto) provider/model";
        let id = "11111111-2222-4333-8444-555555555555";
        let label = "AC ready ERERESIiQzOERFVVVVVVVQ";
        let compact = screen(
            &[RULE, "", RULE, "AC ready", " ERERESI", "iQzOERFV", "VVVVVVQ", directory],
            0,
            1,
        );
        let compact = Screen { width: 8, ..compact };
        assert!(pi_clear(&compact, Some(id)));
        for width in [124, 35, 70, 124] {
            let rule = "─".repeat(width);
            let status = if width == 35 {
                "↑1.1M ↓427k R233M CH99.9% 92.8%/..."
            } else {
                footer
            };
            let mut view = screen(&[&rule, "", &rule, label, directory, status], 0, 1);
            view.width = width as u32;
            let clear = |s: &Screen| pi_registered(s, Some(id), Some((id, Some(1))));
            assert_eq!(input_clear(Agent::Pi, &view, 0, None), Some(false));
            assert!(!pi_registered(&view, Some(id), None));
            assert!(!pi_registered(&view, Some("other"), Some((id, Some(1)))));
            assert!(!pi_registered(&view, Some(id), Some((id, Some(2)))));
            view.width += 1;
            assert!(!clear(&view));
            view.width -= 1;
            assert!(clear(&view));
            view.cursor.x = 2;
            assert!(!clear(&view));
            view.text = view.text.replace(label, &format!("  {label}"));
            assert!(clear(&view));
            view.cursor.x = 0;
            assert!(!clear(&view));
            view.text = view.text.replace(&format!("  {label}"), label);
            assert!(!pi_clear(&view, Some("22222222-2222-4333-8444-555555555555")));
            assert!(!pi_clear(&view, None));
            let mut old = screen(&[&rule, "", &rule, directory, footer], 0, 1);
            old.width = view.width;
            assert!(!clear(&old));
            for (from, to) in [
                (label, "AC held"),
                (label, "dialog"),
                (label, "AC ready"),
                ("AC ready", "AC ready..."),
                ("AC ready", "AC ready extra"),
                ("\n\n", "\ndraft\n"),
                ("\nAC ready", "─\nAC ready"),
            ] {
                let mut changed = screen(&[], 0, 1);
                changed.width = view.width;
                changed.text = view.text.replace(from, to);
                assert!(!clear(&changed));
            }
            view.mode = "copy-mode".into();
            assert!(!clear(&view));
            view.mode.clear();
            view.cursor.visible = false;
            assert!(!clear(&view));
        }
    }

    #[test]
    fn pi_requires_an_empty_composer_between_equal_rules() {
        let legacy = |s: &Screen| pi_registered(s, Some("legacy"), Some(("legacy", None)));
        let directory = "~/.cache/agent-company/slots/3/tree (worker)";
        let footer = "0.0%/1.0M (auto) deepseek/deepseek-v4.1-flash-eco";
        let rows = [RULE, "", RULE, directory, footer];
        assert!(legacy(&screen(&rows, 0, 1)));
        let santa = footer.replace("-eco", "-santa");
        assert!(legacy(&screen(&[RULE, "", RULE, directory, &santa], 0, 1)));
        let used = "↑1.2k ↓300 2.1%/1.0M (auto) deepseek/deepseek-v4.1-flash-eco";
        assert!(legacy(&screen(&[RULE, "", RULE, directory, used], 0, 1)));
        let provider = "2.1%/1.0M (auto) (other-provider) deepseek/deepseek-v4.1-flash-eco";
        assert!(!legacy(&screen(&[RULE, "", RULE, directory, provider], 0, 1)));
        let routed = "2.1%/1.0M (auto) deepseek/deepseek-v4.1-flash-eco → other/model";
        assert!(!legacy(&screen(&[RULE, "", RULE, directory, routed], 0, 1)));
        assert!(!legacy(&screen(&rows, 1, 1)));
        assert!(!legacy(&screen(&[RULE, "draft", RULE, directory, footer], 0, 1)));
        assert!(!legacy(&screen(&["menu", "", RULE, directory, footer], 0, 1)));
        assert!(!legacy(&screen(&[RULE, "draft", RULE, directory, footer], 5, 1)));
        assert!(!legacy(&screen(&["───", "", "────", directory, footer], 0, 1)));
        assert!(!legacy(&screen(&[RULE, "", RULE, "not a directory", footer], 0, 1)));
        let suffix = ["deepseek/deepseek-v4.1-flash-eco", "-other /1.0M"].concat();
        assert!(!legacy(&screen(&[RULE, "", RULE, directory, &suffix], 0, 1)));
        let truncated = "0.0%/1.0M (auto)   deepseek/deepseek-v4.1-flash-";
        assert!(!legacy(&screen(&[RULE, "", RULE, directory, truncated], 0, 1)));
        for gap in ["  ", "      "] {
            let line = format!("0.0%/1.0M (auto){gap}local/fixture-mod");
            let mut aligned = screen(&[RULE, "", RULE, directory, &line], 0, 1);
            aligned.width = line.len() as u32;
            assert_eq!(legacy(&aligned), gap.len() > 2);
        }
        let mut narrow = screen(&[RULE, "", RULE, directory, truncated], 0, 1);
        narrow.width = 40;
        assert!(!legacy(&narrow));
        let mut hidden = screen(&[RULE, "", RULE, directory, footer], 0, 1);
        hidden.cursor.visible = false;
        assert!(!legacy(&hidden));
        let mut menu = screen(&[RULE, "", RULE, directory, footer], 0, 1);
        menu.mode = "copy".into();
        assert!(!legacy(&menu));
        assert!(!legacy(&screen(&[RULE, "", RULE, "dialog controls"], 0, 1)));
        let dim = [RULE, "draft", RULE, directory, footer];
        assert!(!legacy(&screen(&dim, 0, 1)));
    }
}
