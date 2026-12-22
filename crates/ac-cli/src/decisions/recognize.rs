use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::HashSet;

const DECODE_ROUNDS: usize = 4;
const PIECE: usize = 4;
const FRAGMENT: usize = 12;
const COMPONENT: usize = 8;

struct Needles {
    exact: Vec<String>,
    plain: Vec<Vec<char>>,
    path_words: HashSet<Vec<char>>,
}

pub(super) fn found(text: &str, secrets: &[String]) -> bool {
    let views = decoded(text);
    let plain: Vec<Vec<char>> = views.iter().map(|view| normal(view)).collect();
    let folded: Vec<String> = views.iter().map(|view| view.to_lowercase()).collect();
    let needles: Vec<Needles> = secrets
        .iter()
        .filter(|secret| !secret.is_empty())
        .map(|secret| needles(secret))
        .collect();
    let mut wanted: HashSet<&[char]> = HashSet::new();
    for needle in needles.iter().flat_map(|needles| &needles.plain) {
        for size in sizes(needle.len()) {
            wanted.extend(needle.windows(size));
        }
    }
    plain.iter().zip(&folded).any(|(plain, folded)| {
        let mut seen = HashSet::new();
        let lengths: HashSet<usize> = wanted.iter().map(|gram| gram.len()).collect();
        for size in lengths {
            seen.extend(plain.windows(size).filter(|gram| wanted.contains(gram)));
        }
        needles.iter().any(|needles| {
            needles.exact.iter().any(|value| folded.contains(value))
                || needles
                    .plain
                    .iter()
                    .any(|needle| present(needle, &seen, &needles.path_words))
        })
    })
}

fn sizes(length: usize) -> Vec<usize> {
    if length < 2 * PIECE {
        return vec![length];
    }
    (PIECE..2 * PIECE).chain([FRAGMENT.min(length)]).collect()
}

fn present(needle: &[char], seen: &HashSet<&[char]>, path_words: &HashSet<Vec<char>>) -> bool {
    if needle.len() < 2 * PIECE {
        return seen.contains(needle);
    }
    if needle
        .windows(FRAGMENT.min(needle.len()))
        .any(|run| seen.contains(run) && !path_words.contains(run))
    {
        return true;
    }
    let mut reached = vec![false; needle.len() + 1];
    reached[0] = true;
    for end in PIECE..=needle.len() {
        reached[end] = (PIECE..2 * PIECE)
            .filter(|size| *size <= end)
            .any(|size| reached[end - size] && seen.contains(&needle[end - size..end]));
    }
    reached[needle.len()]
}

fn needles(secret: &str) -> Needles {
    let mut exact = vec![secret.to_lowercase()];
    let mut plain = Vec::new();
    let mut path_words = HashSet::new();
    let mut named_runs = HashSet::new();
    for view in decoded(secret) {
        let lines: Vec<&str> = view
            .lines()
            .filter(|line| !line.trim().is_empty())
            .collect();
        let components = components(&view);
        path_words.extend(path_word_runs(&view));
        for part in &components {
            for run in normal(part).windows(FRAGMENT) {
                named_runs.insert(run.to_vec());
            }
        }
        let components = components.iter().map(String::as_str);
        for part in std::iter::once(view.as_str())
            .chain(lines)
            .chain(components)
        {
            for form in [part.to_owned(), hex(part.as_bytes())]
                .into_iter()
                .chain(base64_cores(part.as_bytes()))
            {
                let form = normal(&form);
                if form.len() >= PIECE {
                    plain.push(form);
                }
            }
        }
        exact.push(view.to_lowercase());
    }
    exact.retain(|value| !value.is_empty());
    path_words.retain(|run| !named_runs.contains(run));
    Needles {
        exact,
        plain,
        path_words,
    }
}

const STRUCTURE: &str = ":/?#@&=;,|\"'`<>()[]{}\\";

fn structure(c: char) -> bool {
    c.is_whitespace() || STRUCTURE.contains(c)
}

fn urls(value: &str) -> impl Iterator<Item = &str> {
    value.match_indices("://").map(|(at, mark)| {
        let rest = &value[at + mark.len()..];
        let ends = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`');
        rest.split(ends).next().unwrap_or(rest)
    })
}

fn path_word_runs(value: &str) -> impl Iterator<Item = Vec<char>> {
    urls(value)
        .filter_map(|url| url.split(['?', '#']).next()?.split_once('/'))
        .filter(|(_, path)| !path.contains(['@', ':']))
        .flat_map(|(_, path)| path.split(|c: char| !c.is_alphanumeric()))
        .filter(|word| word.chars().all(|c| c.is_ascii_lowercase()))
        .flat_map(|word| {
            let word: Vec<char> = word.chars().collect();
            word.windows(FRAGMENT)
                .map(<[char]>::to_vec)
                .collect::<Vec<_>>()
        })
}

fn named_value(value: &str, assigned: usize) -> Option<&str> {
    const NAMES: &[&str] = &["pass", "pwd", "secret", "token", "key", "credential"];
    let before = value[..assigned].trim_end();
    let before = before.trim_end_matches(['"', '\'', '\\']);
    let name = before.rsplit(structure).next()?.to_lowercase();
    let after = value[assigned + 1..].trim_start();
    if !NAMES.iter().any(|word| name.contains(word)) || after.starts_with("//") {
        return None;
    }
    let Some(quote) = after.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
        let ends = |c: char| c.is_whitespace() || matches!(c, '&' | '"' | '\'');
        return after.split(ends).next();
    };
    let inside = &after[1..];
    let mut escaped = false;
    let end = inside.find(|c| {
        let closes = c == quote && !escaped;
        escaped = c == '\\' && !escaped;
        closes
    });
    Some(&inside[..end.unwrap_or(inside.len())])
}

fn components(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    for url in urls(value) {
        let authority = url.find(['/', '?', '#']).unwrap_or(url.len());
        for (at, _) in url.match_indices('@') {
            let user = &url[..at];
            if at < authority || user.contains(':') {
                parts.extend(user.splitn(2, ':'));
            }
        }
    }
    for (at, _) in value.match_indices(['=', ':']) {
        if let Some(named) = named_value(value, at) {
            parts.push(named);
            parts.extend(named.split(structure).next());
        }
    }
    parts.extend(value.split(structure).filter(|part| {
        part.chars().any(char::is_numeric) && part.chars().any(char::is_alphabetic)
    }));
    parts
        .into_iter()
        .flat_map(decoded)
        .filter(|part| normal(part).len() >= COMPONENT)
        .collect()
}

fn normal(text: &str) -> Vec<char> {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn base64_cores(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    (0..3).filter_map(|skip| {
        let rest = bytes.get(skip..)?;
        Some(STANDARD.encode(&rest[..rest.len() / 3 * 3]))
    })
}

fn decoded(text: &str) -> Vec<String> {
    let mut views = vec![text.to_owned()];
    for _ in 0..DECODE_ROUNDS {
        let last = &views[views.len() - 1];
        let next = unescape(&percent(last));
        if next == *last {
            break;
        }
        views.push(next);
    }
    views
}

fn percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let byte = (bytes[at] == b'%')
            .then(|| std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok())
            .flatten()
            .filter(|pair| pair.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        out.push(byte.unwrap_or(bytes[at]));
        at += if byte.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn unescape(text: &str) -> String {
    let code = |digits: Option<&str>| u32::from_str_radix(digits?, 16).ok();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(kind) = rest.chars().next() else {
            break;
        };
        let (value, used) = match kind {
            'n' | 'r' | 't' | 'b' | 'f' => (Some('\n'), 1),
            'x' => (code(rest.get(1..3)).and_then(char::from_u32), 3),
            'u' => match code(rest.get(1..5)) {
                Some(high @ 0xD800..=0xDBFF) => {
                    let low = rest
                        .get(5..7)
                        .filter(|next| *next == "\\u")
                        .and_then(|_| code(rest.get(7..11)))
                        .filter(|low| (0xDC00..=0xDFFF).contains(low));
                    let joined = low.map(|low| 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00));
                    (joined.and_then(char::from_u32), 11)
                }
                unit => (unit.and_then(char::from_u32), 5),
            },
            other => (Some(other), other.len_utf8()),
        };
        match value {
            Some(value) => {
                out.push(value);
                rest = &rest[used..];
            }
            None => {
                out.push(kind);
                rest = &rest[kind.len_utf8()..];
            }
        }
    }
    out.push_str(rest);
    out
}
