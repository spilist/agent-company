use super::{
    DATA_NOTICE, ERROR_IDENTIFIER, FORBIDDEN_CLASSES, Issue, NoticeEntry, VOID_TAGS, error_text,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
enum AttrValue {
    None,
    Static(String),
    Dynamic(String),
}

fn expression_error(expression: &str) -> Option<String> {
    let chars: Vec<char> = expression.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' || c == '`' {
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
            if quote == '`' {
                if error_text(&value) {
                    return Some("template text".into());
                }
            } else {
                let word = value.trim().to_lowercase();
                if word != "available" && word != "unavailable" && error_text(&value) {
                    return Some(value);
                }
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

fn line_at(chars: &[char], position: usize) -> usize {
    1 + chars[..position.min(chars.len())]
        .iter()
        .filter(|c| **c == '\n')
        .count()
}

fn add_issue(issues: &mut Vec<Issue>, file: &str, line: usize, message: String) {
    issues.push(Issue {
        file: file.to_owned(),
        line,
        message,
    });
}

fn attr_static(value: &AttrValue) -> Option<&str> {
    match value {
        AttrValue::Static(text) => Some(text),
        _ => None,
    }
}

fn matching_brace(chars: &[char], start: usize) -> usize {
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

fn matching_angle(chars: &[char], start: usize) -> usize {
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
            depth = depth.saturating_sub(1);
        } else if c == '>' && depth == 0 {
            return i;
        }
        i += 1;
    }
    chars.len().saturating_sub(1)
}

fn parse_attributes(chars: &[char]) -> Vec<(String, AttrValue, usize)> {
    let mut attrs = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() && !matches!(chars[i], '=' | '/' | '>') {
            i += 1;
        }
        let name: String = chars[start..i].iter().collect();
        if name.is_empty() {
            i += 1;
            continue;
        }
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut value = AttrValue::None;
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i < chars.len() && matches!(chars[i], '\'' | '"') {
                let quote = chars[i];
                i += 1;
                let mut text = String::new();
                while i < chars.len() && chars[i] != quote {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        text.push(chars[i + 1]);
                        i += 2;
                    } else {
                        text.push(chars[i]);
                        i += 1;
                    }
                }
                i += 1;
                value = if text.contains('{') {
                    AttrValue::Dynamic(text)
                } else {
                    AttrValue::Static(text)
                };
            } else if i < chars.len() && chars[i] == '{' {
                let end = matching_brace(chars, i);
                value = AttrValue::Dynamic(chars[i + 1..end.min(chars.len())].iter().collect());
                i = end + 1;
            } else {
                let start = i;
                while i < chars.len() && !chars[i].is_whitespace() && !matches!(chars[i], '/' | '>')
                {
                    i += 1;
                }
                value = AttrValue::Static(chars[start..i].iter().collect());
            }
        }
        attrs.push((name, value, start));
    }
    attrs
}

fn starts_with_at(chars: &[char], at: usize, text: &str) -> bool {
    let needle: Vec<char> = text.chars().collect();
    chars
        .get(at..at + needle.len())
        .is_some_and(|rest| rest == needle.as_slice())
}

fn skip_element(chars: &[char], start: usize, closing: &str) -> usize {
    let needle: Vec<char> = closing.chars().collect();
    let mut i = start;
    while i + needle.len() <= chars.len() {
        if chars[i..i + needle.len()] == needle[..] {
            let mut end = i + needle.len();
            while end < chars.len() && chars[end] != '>' {
                end += 1;
            }
            return (end + 1).min(chars.len());
        }
        i += 1;
    }
    chars.len()
}

pub fn audit_source(
    source: &str,
    file: &str,
    entries: &BTreeMap<String, NoticeEntry>,
    referenced: &mut BTreeSet<String>,
) -> Vec<Issue> {
    let chars: Vec<char> = source.chars().collect();
    let mut issues = Vec::new();
    struct Scope {
        name: String,
        notice: bool,
        neutral: bool,
    }
    let mut stack: Vec<Scope> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if starts_with_at(&chars, i, "<!--") {
            let mut j = i + 4;
            while j + 2 < chars.len() && !starts_with_at(&chars, j, "-->") {
                j += 1;
            }
            i = (j + 3).min(chars.len());
            continue;
        }
        if chars[i] == '<' {
            if starts_with_at(&chars, i, "<script")
                && chars
                    .get(i + 7)
                    .is_none_or(|c| c.is_whitespace() || *c == '>')
            {
                i = skip_element(&chars, i + 1, "</script");
                continue;
            }
            if starts_with_at(&chars, i, "<style")
                && chars
                    .get(i + 6)
                    .is_none_or(|c| c.is_whitespace() || *c == '>')
            {
                i = skip_element(&chars, i + 1, "</style");
                continue;
            }
            if chars.get(i + 1) == Some(&'/') {
                let mut j = i + 2;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                let start = j;
                while j < chars.len() && !chars[j].is_whitespace() && chars[j] != '>' {
                    j += 1;
                }
                let name: String = chars[start..j].iter().collect();
                while j < chars.len() && chars[j] != '>' {
                    j += 1;
                }
                if let Some(position) = stack
                    .iter()
                    .rposition(|scope| scope.name.eq_ignore_ascii_case(&name))
                {
                    stack.truncate(position);
                }
                i = (j + 1).min(chars.len());
                continue;
            }
            if matches!(chars.get(i + 1), Some('!' | '?')) {
                let j = matching_angle(&chars, i + 1);
                i = (j + 1).min(chars.len());
                continue;
            }
            let end = matching_angle(&chars, i + 1);
            let inner: Vec<char> = chars[(i + 1).min(end)..end].to_vec();
            let mut k = 0usize;
            while k < inner.len() && !inner[k].is_whitespace() && !matches!(inner[k], '/' | '>') {
                k += 1;
            }
            let name: String = inner[..k].iter().collect();
            let self_close = inner
                .iter()
                .rposition(|c| !c.is_whitespace())
                .is_some_and(|p| inner[p] == '/');
            let attrs = parse_attributes(&inner[k..]);
            let mut neutral_here = false;
            if name == "Notice" {
                let id_attr = attrs.iter().find(|(attr, _, _)| attr == "id");
                match id_attr {
                    None => add_issue(
                        &mut issues,
                        file,
                        line_at(&chars, i),
                        "<Notice> needs a static id from src/notices.json".into(),
                    ),
                    Some((_, value, offset)) => {
                        let position = i + 1 + k + offset;
                        match attr_static(value) {
                            Some(id) if !id.is_empty() => {
                                if entries.contains_key(id) {
                                    referenced.insert(id.to_owned());
                                } else {
                                    add_issue(
                                        &mut issues,
                                        file,
                                        line_at(&chars, position),
                                        format!("<Notice id=\"{id}\"> is not in src/notices.json"),
                                    );
                                }
                            }
                            _ => add_issue(
                                &mut issues,
                                file,
                                line_at(&chars, position),
                                "<Notice> id must be a static string literal".into(),
                            ),
                        }
                    }
                }
            } else if !name.starts_with("svelte:") {
                for (attr, value, offset) in &attrs {
                    let position = i + 1 + k + offset;
                    if attr == "data-label" {
                        neutral_here = true;
                        continue;
                    }
                    if attr == "role" {
                        match value {
                            AttrValue::Static(role) => {
                                if role
                                    .to_lowercase()
                                    .split_whitespace()
                                    .any(|word| matches!(word, "alert" | "status"))
                                {
                                    add_issue(
                                        &mut issues,
                                        file,
                                        line_at(&chars, position),
                                        format!("raw role=\"{role}\" must be emitted by <Notice>"),
                                    );
                                }
                            }
                            AttrValue::Dynamic(_) => add_issue(
                                &mut issues,
                                file,
                                line_at(&chars, position),
                                "raw role=\"{dynamic}\" must be emitted by <Notice>".into(),
                            ),
                            AttrValue::None => add_issue(
                                &mut issues,
                                file,
                                line_at(&chars, position),
                                "raw role=\"{dynamic}\" must be emitted by <Notice>".into(),
                            ),
                        }
                    }
                    if attr == "class" {
                        match value {
                            AttrValue::Static(classes) => {
                                for token in classes.split_whitespace() {
                                    if FORBIDDEN_CLASSES.contains(&token) {
                                        add_issue(
                                            &mut issues,
                                            file,
                                            line_at(&chars, position),
                                            format!(
                                                "notice class \"{token}\" must render through <Notice>"
                                            ),
                                        );
                                    }
                                }
                            }
                            AttrValue::Dynamic(expression) => {
                                if let Some(hit) = expression_error(expression) {
                                    add_issue(
                                        &mut issues,
                                        file,
                                        line_at(&chars, position),
                                        format!(
                                            "notice class expression \"{hit}\" must render through <Notice>"
                                        ),
                                    );
                                }
                            }
                            AttrValue::None => {}
                        }
                    }
                    if let Some(token) = attr.strip_prefix("class:")
                        && FORBIDDEN_CLASSES.contains(&token)
                    {
                        add_issue(
                            &mut issues,
                            file,
                            line_at(&chars, position),
                            format!(
                                "notice class directive \"{token}\" must render through <Notice>"
                            ),
                        );
                    }
                }
            }
            let void = VOID_TAGS.contains(&name.as_str());
            if !self_close && !void {
                let notice = name == "Notice";
                stack.push(Scope {
                    name,
                    notice,
                    neutral: neutral_here,
                });
            }
            i = (end + 1).min(chars.len());
            continue;
        }
        if chars[i] == '{' {
            let end = matching_brace(&chars, i);
            let inner: String = chars[(i + 1).min(end)..end].iter().collect();
            let trimmed = inner.trim_start();
            if !trimmed.starts_with(['#', '/', ':', '@'])
                && !stack.iter().any(|scope| scope.notice)
                && !stack.iter().any(|scope| scope.neutral)
                && let Some(hit) = expression_error(&inner)
            {
                add_issue(
                    &mut issues,
                    file,
                    line_at(&chars, i),
                    format!("error/notice expression \"{hit}\" must render through <Notice>"),
                );
            }
            i = (end + 1).min(chars.len());
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i] != '<' && chars[i] != '{' {
            i += 1;
        }
        if !stack.iter().any(|scope| scope.notice) && !stack.iter().any(|scope| scope.neutral) {
            let text: String = chars[start..i].iter().collect();
            if error_text(&text) {
                let shown: String = text.trim().chars().take(80).collect();
                add_issue(
                    &mut issues,
                    file,
                    line_at(&chars, start),
                    format!("error/notice text \"{shown}\" must render through <Notice>"),
                );
            }
        }
    }
    for found in DATA_NOTICE.captures_iter(source) {
        let id = &found[1];
        if entries.contains_key(id) {
            referenced.insert(id.to_owned());
        } else {
            add_issue(
                &mut issues,
                file,
                1 + source[..found.get(0).unwrap().start()]
                    .matches('\n')
                    .count(),
                format!("data-notice=\"{id}\" is not in src/notices.json"),
            );
        }
    }
    issues
}
