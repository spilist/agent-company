use super::{Kind, Lines};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

mod tokenizer;

use tokenizer::TOKENIZER;

#[derive(Serialize)]
struct WebInput<'a> {
    path: &'a str,
    language: &'a str,
    text: &'a str,
}

#[derive(Clone, Deserialize)]
pub(super) struct WebComment {
    text: String,
    code: bool,
    #[serde(default)]
    leading: bool,
    #[serde(default)]
    svelte_leading: bool,
}

#[derive(Deserialize)]
struct WebResult {
    path: String,
    comments: Vec<WebComment>,
}

fn has_modules(path: &Path) -> bool {
    ["typescript", "svelte", "@csstools/css-tokenizer"]
        .iter()
        .all(|name| path.join(name).join("package.json").is_file())
}

fn node_modules(root: &Path) -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("AC_COMMENT_NODE_PATH") {
        let path = PathBuf::from(path);
        if has_modules(&path) {
            return Ok(path);
        }
    }
    let mut starts = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(root) = root.canonicalize() {
        starts.push(root);
    }
    for start in starts {
        for ancestor in start.ancestors() {
            for candidate in [
                ancestor.join("web/node_modules"),
                ancestor.join("node_modules"),
            ] {
                if has_modules(&candidate) {
                    return Ok(candidate);
                }
            }
        }
    }
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/node_modules");
    if has_modules(&built) {
        return Ok(built);
    }
    Err(io::Error::other(
        "comment tokenizer node modules not found: install web dependencies",
    ))
}

pub(super) fn web_results(
    root: &Path,
    files: &[(String, Kind, String)],
    node: fn() -> Command,
) -> io::Result<BTreeMap<String, Vec<WebComment>>> {
    if files.is_empty() {
        return Ok(BTreeMap::new());
    }
    let modules = node_modules(root)?;
    let input = files
        .iter()
        .map(|(path, kind, text)| WebInput {
            path,
            language: if *kind == Kind::Svelte {
                "svelte"
            } else {
                "ts"
            },
            text,
        })
        .collect::<Vec<_>>();
    let payload = serde_json::to_vec(&input).map_err(io::Error::other)?;
    let mut child = node()
        .arg("-e")
        .arg(TOKENIZER)
        .env("NODE_PATH", &modules)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| io::Error::other(format!("comment tokenizer failed to start: {error}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(&payload)?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "comment tokenizer failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let results: Vec<WebResult> = serde_json::from_slice(&output.stdout)
        .map_err(|error| io::Error::other(format!("comment tokenizer output: {error}")))?;
    Ok(results
        .into_iter()
        .map(|result| (result.path, result.comments))
        .collect())
}

fn delimiter_only(line: &str) -> bool {
    let line = line.trim();
    !line.is_empty()
        && line
            .bytes()
            .all(|byte| matches!(byte, b'/' | b'*' | b'<' | b'!' | b'-' | b'>'))
}

fn ts_suppress_directive(raw: &str, opener: &str, word: &str) -> bool {
    if matches!(opener, "//" | "///") {
        raw.strip_prefix(opener).unwrap_or(raw).trim_ascii() == word
    } else if matches!(opener, "/*" | "/**") {
        let last = raw.lines().next_back().unwrap_or("");
        last.trim_ascii_start()
            .trim_start_matches(['/', '*'])
            .strip_suffix("*/")
            .unwrap_or(last)
            .trim_ascii()
            == word
    } else {
        false
    }
}

fn vite_ignore(raw: &str) -> bool {
    raw.strip_prefix("/*")
        .and_then(|rest| rest.strip_suffix("*/"))
        .is_some_and(|inner| inner.trim_ascii() == "@vite-ignore")
}

pub(super) fn web_lines(kind: Kind, comments: Vec<WebComment>, directives: &[String]) -> Lines {
    let mut lines = Lines::default();
    for comment in comments {
        let raw = &comment.text;
        let opener = if raw.starts_with("///") {
            "///"
        } else if raw.starts_with("//") {
            "//"
        } else if raw.starts_with("/**") {
            "/**"
        } else if raw.starts_with("/*") {
            "/*"
        } else if raw.starts_with("<!--") {
            "<!--"
        } else {
            ""
        };
        let raw_lines: Vec<&str> = raw.split('\n').collect();
        let first = raw
            .strip_prefix(opener)
            .unwrap_or(raw)
            .lines()
            .next()
            .unwrap_or("");
        let first_word = first.split_whitespace().next().unwrap_or("");
        let named = if first_word
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("@ts-"))
        {
            first_word
                .split_once(':')
                .map_or(first_word, |(name, _)| name)
        } else {
            first_word
        };
        let name_ok = |name: &str| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-/@".contains(&byte))
        };
        let svelte_rules = |arguments: &str| {
            let mut rest = arguments.trim_ascii_start();
            loop {
                let length = rest
                    .bytes()
                    .take_while(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'-')
                    })
                    .count();
                if length == 0 {
                    return false;
                }
                rest = &rest[length..];
                if let Some(after) = rest.strip_prefix(',') {
                    rest = after.trim_ascii_start();
                    if rest.is_empty() {
                        return true;
                    }
                } else {
                    return rest.trim_ascii().is_empty();
                }
            }
        };
        let linter_rules = |arguments: &[&str]| {
            let joined = arguments.join(" ");
            arguments.is_empty()
                || joined.split(',').all(|rule| {
                    let rule = rule.trim_ascii();
                    !rule.contains("--") && name_ok(rule)
                })
        };
        let linter_text = if opener == "//" {
            Some(first.trim_ascii())
        } else if opener == "/*" {
            raw.strip_prefix("/*")
                .and_then(|rest| rest.strip_suffix("*/"))
                .map(str::trim_ascii)
        } else {
            None
        };
        let svelte_text = if opener == "<!--" {
            raw.strip_prefix("<!--")
                .and_then(|rest| rest.strip_suffix("-->"))
                .map(str::trim_ascii)
        } else if comment.svelte_leading && matches!(opener, "//" | "/*") {
            raw.strip_prefix(opener)
                .and_then(|rest| {
                    if opener == "/*" {
                        rest.strip_suffix("*/")
                    } else {
                        Some(rest)
                    }
                })
                .map(str::trim_ascii)
        } else {
            None
        }
        .unwrap_or("");
        let (svelte_named, svelte_arguments) = svelte_text
            .split_once(|character: char| character.is_ascii_whitespace())
            .unwrap_or((svelte_text, ""));
        let allowed = (comment.code && matches!(opener, "//" | "///" | "/*" | "/**"))
            || (kind == Kind::Svelte
                && (opener == "<!--"
                    || (comment.code && comment.svelte_leading && matches!(opener, "//" | "/*"))));
        let mut directive_word = None;
        if allowed {
            for word in directives {
                let matched = match word.as_str() {
                    "<reference" => {
                        opener == "///"
                            && named.eq_ignore_ascii_case(word)
                            && comment.leading
                            && reference_directive(first)
                    }
                    "svelte-ignore" => {
                        kind == Kind::Svelte
                            && (opener == "<!--" || comment.svelte_leading)
                            && svelte_named == word
                            && svelte_rules(svelte_arguments)
                    }
                    "@ts-expect-error" | "@ts-ignore" => ts_suppress_directive(raw, opener, word),
                    "@ts-check" | "@ts-nocheck" => {
                        first.trim_ascii().eq_ignore_ascii_case(word)
                            && comment.leading
                            && matches!(opener, "//" | "///")
                    }
                    "@vite-ignore" => vite_ignore(raw),
                    word if word.starts_with("oxlint-") || word.starts_with("eslint-") => {
                        let Some(text) = linter_text else {
                            continue;
                        };
                        let mut words = text.split_ascii_whitespace();
                        let linter_named = words.next().unwrap_or("");
                        let arguments: Vec<&str> = words.collect();
                        let named_ok = if word.ends_with("-enable") {
                            linter_named == word
                        } else {
                            ["", "-line", "-next-line"]
                                .iter()
                                .any(|suffix| linter_named.strip_suffix(suffix) == Some(word))
                        };
                        named_ok && linter_rules(&arguments)
                    }
                    _ => false,
                };
                if matched {
                    directive_word = Some(word.as_str());
                    break;
                }
            }
        }
        for (index, line) in raw_lines.iter().enumerate() {
            if let Some(word) = directive_word {
                let skip = delimiter_only(line)
                    || match word {
                        "@ts-expect-error" | "@ts-ignore" if matches!(opener, "/*" | "/**") => {
                            line.trim().is_empty() || index + 1 == raw_lines.len()
                        }
                        _ => true,
                    };
                if skip {
                    continue;
                }
            }
            lines[2].push(line.trim().to_owned());
        }
    }
    lines
}

fn reference_directive(line: &str) -> bool {
    let line = line.trim_ascii();
    let Some(rest) = line.get(.."<reference".len()) else {
        return false;
    };
    if !rest.eq_ignore_ascii_case("<reference") {
        return false;
    }
    let rest = &line["<reference".len()..];
    if !rest
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_whitespace())
    {
        return false;
    }
    let Some(rest) = rest.trim_ascii_end().strip_suffix("/>") else {
        return false;
    };
    let bytes = rest.as_bytes();
    let mut at = 0usize;
    let mut path = false;
    let mut types = false;
    let mut lib = false;
    let mut no_default_lib = false;
    let mut resolution_mode = false;
    let mut preserve = false;
    while at < bytes.len() {
        let space = at;
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at == bytes.len() {
            break;
        }
        if at == space {
            return false;
        }
        let start = at;
        while at < bytes.len()
            && (bytes[at].is_ascii_alphanumeric() || matches!(bytes[at], b'-' | b'_'))
        {
            at += 1;
        }
        if at == start {
            return false;
        }
        let name_end = at;
        let name = &rest[start..name_end];
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if bytes.get(at) != Some(&b'=') {
            return false;
        }
        at += 1;
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let quote = match bytes.get(at) {
            Some(b'"') => b'"',
            Some(b'\'') => b'\'',
            _ => return false,
        };
        at += 1;
        let value = at;
        while at < bytes.len() && bytes[at] != quote {
            at += 1;
        }
        if at == value || at >= bytes.len() {
            return false;
        }
        let value = &rest[value..at];
        at += 1;
        let already = if name.eq_ignore_ascii_case("path") {
            std::mem::replace(&mut path, true)
        } else if name.eq_ignore_ascii_case("types") {
            std::mem::replace(&mut types, true)
        } else if name.eq_ignore_ascii_case("lib") {
            std::mem::replace(&mut lib, true)
        } else if name.eq_ignore_ascii_case("no-default-lib") {
            std::mem::replace(&mut no_default_lib, true)
        } else if name.eq_ignore_ascii_case("resolution-mode") {
            std::mem::replace(&mut resolution_mode, true)
        } else if name.eq_ignore_ascii_case("preserve") {
            std::mem::replace(&mut preserve, true)
        } else {
            return false;
        };
        if already {
            return false;
        }
        let value_ok = match name.to_ascii_lowercase().as_str() {
            "path" | "types" | "lib" => !value.is_empty(),
            "no-default-lib" | "preserve" => value == "true",
            "resolution-mode" => matches!(value, "import" | "require"),
            _ => false,
        };
        if !value_ok {
            return false;
        }
    }
    let target = u8::from(path) + u8::from(types) + u8::from(lib);
    if no_default_lib {
        target == 0 && !resolution_mode && !preserve
    } else {
        target == 1 && (!resolution_mode || types)
    }
}
