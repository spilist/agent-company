use super::{ERROR_IDENTIFIER, error_text};

pub(super) fn expression_error(expression: &str) -> Option<String> {
    let chars: Vec<char> = expression.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '`' {
            let mut j = i + 1;
            let mut text = String::new();
            let mut hit = None;
            while j < chars.len() && chars[j] != '`' {
                if chars[j] == '\\' && j + 1 < chars.len() {
                    text.push(chars[j + 1]);
                    j += 2;
                    continue;
                }
                if chars[j] == '$' && chars.get(j + 1) == Some(&'{') {
                    if error_text(&text) {
                        hit = Some("template text".to_owned());
                        break;
                    }
                    text.clear();
                    let end = matching_brace(&chars, j + 1);
                    let inner: String = chars[(j + 2).min(end)..end].iter().collect();
                    if let Some(found) = expression_error(&inner) {
                        hit = Some(found);
                        break;
                    }
                    j = end + 1;
                    continue;
                }
                text.push(chars[j]);
                j += 1;
            }
            if let Some(found) = hit {
                return Some(found);
            }
            if error_text(&text) {
                return Some("template text".into());
            }
            i = (j + 1).min(chars.len());
            continue;
        }
        if c == '\'' || c == '"' {
            let quote = c;
            let mut value = String::new();
            i += 1;
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    value.push(chars[i + 1]);
                    i += 2;
                } else {
                    value.push(chars[i]);
                    i += 1;
                }
            }
            i += 1;
            let word = value.trim().to_lowercase();
            if word != "available" && word != "unavailable" && error_text(&value) {
                return Some(value);
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect();
            if ERROR_IDENTIFIER.is_match(&name) {
                return Some(name);
            }
            continue;
        }
        i += 1;
    }
    None
}

pub(super) fn matching_brace(chars: &[char], start: usize) -> usize {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut i = start;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            if c == '\\' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
        } else if matches!(c, '\'' | '"' | '`') {
            quote = Some(c);
        } else if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
        i += 1;
    }
    chars.len().saturating_sub(1)
}
