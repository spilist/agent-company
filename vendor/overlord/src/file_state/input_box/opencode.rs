//! OpenCode draws its prompt as a box: every row starts with `┃` in one column, the input rows
//! begin two cells after it, the box's last `┃` row names the agent and model, and `╹` closes
//! it. OpenCode 2.5.1 keeps an unsent draft only in memory, so the screen is the one place to
//! see one. Text typed into a draft is submitted with it: `exit` after `DRAFT` sends `DRAFTexit`.

use super::row::row_cells;
use crate::tmux::Screen;

const SIDE: char = '┃';
const BOTTOM: char = '╹';

/// The column of the box edge on row `y`: the edge character after nothing but blanks.
fn edge(text: &str, y: usize, mark: char) -> Option<usize> {
    let cells = row_cells(text, u32::try_from(y).ok()?);
    let at = cells.iter().position(|(c, _)| !c.is_whitespace())?;
    (cells[at].0 == mark).then_some(at)
}

/// What row `y` holds inside the box: the `width` cells after the edge at `column`. A pane wider
/// than 120 cells docks OpenCode's sidebar on the same rows, right of the box.
fn content(text: &str, y: usize, column: usize, width: usize) -> Vec<char> {
    let cells = row_cells(text, y as u32);
    cells.iter().skip(column + 1).take(width).map(|(c, _)| *c).collect()
}

/// Whether the prompt box under the cursor is empty. Every input row is checked, not only the
/// cursor's: in a draft of several lines the cursor can rest on a blank one. `None` when the
/// cursor is not in such a box (a dialog, another view, a layout this reader does not know).
/// A box holding only blank lines reads clear; typed `exit` then trims to `exit` and still exits.
pub(super) fn input_clear(screen: &Screen) -> Option<bool> {
    if !screen.cursor.visible {
        return None;
    }
    let (x, y) = (screen.cursor.x as usize, screen.cursor.y as usize);
    let column = edge(&screen.text, y, SIDE)?;
    if x < column + 3 || content(&screen.text, y, column, 1).first() != Some(&' ') {
        return None;
    }
    let side = |row: usize| edge(&screen.text, row, SIDE) == Some(column);
    let top = (0..y).rev().take_while(|&row| side(row)).last().unwrap_or(y);
    let rows = screen.text.split('\n').count();
    let last = (y..rows).take_while(|&row| side(row)).last()?;
    // The last row names the agent and model; the cursor never rests there, and `╹` follows it.
    if last == y || edge(&screen.text, last + 1, BOTTOM) != Some(column) {
        return None;
    }
    // The box is as wide as the `▀` run that follows `╹`.
    let bottom = row_cells(&screen.text, u32::try_from(last + 1).ok()?);
    let width = bottom.iter().skip(column + 1).take_while(|(c, _)| *c == '▀').count();
    // A cursor past the start of its row rests after text.
    let blank = |row: usize| {
        content(&screen.text, row, column, width)
            .iter()
            .all(|c| c.is_whitespace())
    };
    Some(x == column + 3 && (top..last).all(blank))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmux::Cursor;

    // Rows captured with `tmux capture-pane -p -e` from OpenCode v2.5.1 in a session after an
    // interrupted turn; runs of trailing blanks are shortened.
    const SIDE_ROW: &str = "  \x1b[38;2;118;153;254m┃\x1b[38;2;255;255;255m\x1b[48;2;32;32;32m";
    const PAD: &str = "                    \x1b[48;2;8;8;8m";
    /// Docked sidebar text, drawn right of the box on its rows when the pane is wide.
    const SIDEBAR: &str = "    Connect provider";
    const META: &str = "  \x1b[38;2;118;153;254mBuild\x1b[38;2;255;255;255m \x1b[38;2;128;128;128mauto\x1b[38;2;255;255;255m \x1b[38;2;128;128;128m·\x1b[38;2;255;255;255m Big Pickle \x1b[38;2;128;128;128mOpenCode\x1b[38;2;255;255;255m";
    const BOTTOM_ROW: &str =
        "  \x1b[38;2;118;153;254m╹\x1b[38;2;32;32;32m▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀\x1b[38;2;255;255;255m";
    const FOOTER: &str = "  /tmp/work:main                    shift+tab agents  ctrl+p commands";

    /// A session screen: a transcript row, the box with `lines` as its input rows between two
    /// blank ones, the agent row, the bottom and the footer. The first input row is row 3.
    fn session(lines: &[&str]) -> String {
        boxed(lines, "")
    }

    /// The same screen with `right` drawn after each box row, past the box's 30 cells.
    fn boxed(lines: &[&str], right: &str) -> String {
        let mut rows = vec!["  \x1b[38;2;118;153;254m┃\x1b[0m  say hi".to_owned(), String::new()];
        let side = |text: &str| format!("{SIDE_ROW}{text:<30}{right}{PAD}");
        rows.push(side(""));
        rows.extend(lines.iter().map(|line| side(&format!("  {line}"))));
        rows.extend([side(""), side(META), BOTTOM_ROW.to_owned(), FOOTER.to_owned()]);
        rows.join("\n")
    }

    fn read(text: &str, x: u32, y: u32) -> Option<bool> {
        let screen = Screen {
            cursor: Cursor { x, y, visible: true },
            height: text.split('\n').count() as u32,
            text: text.to_owned(),
            width: 120,
            mouse: false,
            mode: String::new(),
        };
        input_clear(&screen)
    }

    #[test]
    fn an_empty_session_prompt_is_clear() {
        assert_eq!(read(&session(&[""]), 5, 3), Some(true));
        // A wide pane's sidebar beside the box is not in it.
        assert_eq!(read(&boxed(&[""], SIDEBAR), 5, 3), Some(true));
        assert_eq!(read(&boxed(&["DRAFT"], SIDEBAR), 5, 3), Some(false));
        // Blank lines alone are no draft: `exit` typed after them still exits.
        assert_eq!(read(&session(&["", "", ""]), 5, 5), Some(true));
    }

    #[test]
    fn a_draft_anywhere_in_the_box_is_not_clear() {
        // The cursor after the draft, at its start, and on a blank line under it.
        assert_eq!(read(&session(&["HUMAN-DRAFTexit"]), 20, 3), Some(false));
        assert_eq!(read(&session(&["HUMAN-DRAFTexit"]), 5, 3), Some(false));
        assert_eq!(read(&session(&["line1", ""]), 5, 4), Some(false));
        assert_eq!(read(&session(&["", "line2"]), 5, 3), Some(false));
        assert_eq!(read(&session(&["한글 초안"]), 5, 3), Some(false));
        // A cursor anywhere past the start of an input row rests after something typed.
        assert_eq!(read(&session(&[""]), 6, 3), Some(false));
    }

    #[test]
    fn the_home_placeholder_is_text_this_reader_cannot_tell_from_a_draft() {
        let placeholder = "\x1b[38;2;128;128;128mAsk anything… \"Fix broken tests\"\x1b[38;2;255;255;255m";
        assert_eq!(read(&session(&[placeholder]), 5, 3), Some(false));
    }

    #[test]
    fn a_cursor_outside_the_prompt_box_reports_nothing() {
        let text = session(&[""]);
        // A dialog's search field, the transcript, the agent row, the bottom, the footer.
        let dialog = "                              \x1b[48;2;20;20;20m    \x1b[38;2;128;128;128mSearch commands";
        assert_eq!(read(dialog, 34, 0), None);
        for (x, y) in [(5, 0), (5, 5), (5, 6), (5, 7), (4, 3), (2, 3)] {
            assert_eq!(read(&text, x, y), None, "{x},{y}");
        }
        let hidden = Screen {
            cursor: Cursor {
                x: 5,
                y: 3,
                visible: false,
            },
            text,
            width: 120,
            height: 8,
            mouse: false,
            mode: String::new(),
        };
        assert_eq!(input_clear(&hidden), None);
        // A box with no agent row or bottom is not one this reader knows.
        let cut = session(&[""]).split('\n').take(5).collect::<Vec<_>>().join("\n");
        assert_eq!(read(&cut, 5, 3), None);
    }
}
