fn apply_sgr(params: &str, dim: &mut bool) {
    let mut it = params.split(';');
    while let Some(param) = it.next() {
        match param {
            "" | "0" | "22" => *dim = false,
            "2" => *dim = true,
            // An extended colour carries its own numbers: `38;5;n` or `38;2;r;g;b`.
            "38" | "48" | "58" => match it.next() {
                Some("5") => drop(it.next()),
                Some("2") => drop(it.nth(2)),
                _ => {}
            },
            _ => {}
        }
    }
}

fn skip_escape(chars: &mut std::str::Chars<'_>, dim: &mut bool) {
    match chars.next() {
        Some('[') => {
            let mut params = String::new();
            for c in chars.by_ref() {
                if ('\x40'..='\x7e').contains(&c) {
                    if c == 'm' {
                        apply_sgr(&params, dim);
                    }
                    return;
                }
                params.push(c);
            }
        }
        // A hyperlink ends with BEL or `ESC \`.
        Some(']') => {
            let mut prev = ' ';
            for c in chars.by_ref() {
                if c == '\x07' || (prev == '\x1b' && c == '\\') {
                    return;
                }
                prev = c;
            }
        }
        _ => {}
    }
}

/// The characters of row `y` of an ANSI capture, each with whether it is drawn dim.
/// The attributes of a row continue from the rows above it.
pub(crate) fn row_cells(text: &str, y: u32) -> Vec<(char, bool)> {
    let (mut dim, mut row, mut cells) = (false, 0, Vec::new());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\n' if row == y => break,
            '\n' => row += 1,
            '\x1b' => skip_escape(&mut chars, &mut dim),
            c if row == y => cells.push((c, dim)),
            _ => {}
        }
    }
    cells
}
