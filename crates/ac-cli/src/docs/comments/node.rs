use super::{Kind, Lines};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Stdio,
};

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
}

#[derive(Deserialize)]
struct WebResult {
    path: String,
    comments: Vec<WebComment>,
}

const TOKENIZER: &str = r#"
const fs = require('fs');
const ts = require('typescript');
const svelte = require('svelte/compiler');
const input = JSON.parse(fs.readFileSync(0, 'utf8'));
function tsComments(text) {
  const sf = ts.createSourceFile('x.ts', text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const tokens = [];
  function walk(node) {
    const children = node.getChildren(sf);
    if (children.length === 0) { tokens.push(node); return; }
    for (const child of children) walk(child);
  }
  walk(sf);
  const seen = new Map();
  const add = (ranges) => { for (const range of ranges || []) seen.set(range.pos, range); };
  for (const token of tokens) {
    add(ts.getLeadingCommentRanges(text, token.getFullStart()));
    add(ts.getTrailingCommentRanges(text, token.end));
  }
  add(ts.getLeadingCommentRanges(text, 0));
  add(ts.getTrailingCommentRanges(text, text.length));
  return [...seen.values()].sort((a, b) => a.pos - b.pos)
    .map((range) => ({ text: text.slice(range.pos, range.end), code: true }));
}
function svelteComments(text) {
  const ast = svelte.parse(text, { modern: true });
  const seen = new Map();
  const add = (start, end, code) => {
    if (typeof start !== 'number' || typeof end !== 'number') return;
    const key = start + ':' + end;
    if (!seen.has(key)) seen.set(key, { pos: start, end, code, text: text.slice(start, end) });
  };
  const visited = new Set();
  function walk(node) {
    if (!node || typeof node !== 'object' || visited.has(node)) return;
    visited.add(node);
    if (node.type === 'Comment') add(node.start, node.end, false);
    if (Array.isArray(node.comments)) {
      for (const comment of node.comments) {
        if (comment && typeof comment.start === 'number' && typeof comment.end === 'number') {
          add(comment.start, comment.end, comment.type !== 'CSSComment');
        }
      }
    }
    for (const key of Object.keys(node)) {
      if (key === 'loc' || key === 'parent' || key === 'comments') continue;
      const value = node[key];
      if (Array.isArray(value)) {
        for (const item of value) walk(item);
      } else if (value && typeof value === 'object') {
        walk(value);
      }
    }
  }
  walk(ast);
  return [...seen.values()].sort((a, b) => a.pos - b.pos)
    .map((comment) => ({ text: comment.text, code: comment.code }));
}
const output = input.map((file) => ({
  path: file.path,
  comments: file.language === 'svelte' ? svelteComments(file.text) : tsComments(file.text),
}));
process.stdout.write(JSON.stringify(output));
"#;

fn has_modules(path: &Path) -> bool {
    path.join("typescript/package.json").is_file() && path.join("svelte/package.json").is_file()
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
    let mut child = crate::workspace::look::node_command()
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

pub(super) fn web_lines(kind: Kind, comments: Vec<WebComment>, directives: &[String]) -> Lines {
    let mut lines = Lines::default();
    for comment in comments {
        let raw = &comment.text;
        let opener = if raw.starts_with("///") {
            "///"
        } else if raw.starts_with("//") {
            "//"
        } else if raw.starts_with("/*") {
            "/*"
        } else if raw.starts_with("<!--") {
            "<!--"
        } else {
            ""
        };
        let first = raw
            .strip_prefix(opener)
            .unwrap_or(raw)
            .lines()
            .next()
            .unwrap_or("");
        let mut words = first
            .split_whitespace()
            .map(|word| word.trim_end_matches("*/").trim_end_matches("-->"))
            .filter(|word| !word.is_empty() && *word != "/>");
        let named = words.next().unwrap_or("");
        let arguments: Vec<&str> = words.collect();
        let name_ok = |name: &str| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-/@".contains(&byte))
        };
        let svelte_rules = || arguments.iter().all(|rule| name_ok(rule));
        let oxlint_rules = || {
            let joined = arguments.join(" ");
            arguments.is_empty() || joined.split(',').all(|rule| name_ok(rule.trim()))
        };
        let allowed = match (opener, comment.code) {
            ("///", true) => named == "<reference",
            ("<!--", false) => kind == Kind::Svelte && named == "svelte-ignore",
            ("//" | "/*", true) => named != "<reference" && named != "svelte-ignore",
            _ => false,
        };
        let directive = allowed
            && directives.iter().any(|word| match word.as_str() {
                "<reference" => {
                    named == word && arguments.len() == 1 && arguments[0].contains("=\"")
                }
                "svelte-ignore" => named == word && svelte_rules(),
                word if word.starts_with("oxlint-") => {
                    ["", "-line", "-next-line"]
                        .iter()
                        .any(|suffix| named.strip_suffix(suffix) == Some(word))
                        && oxlint_rules()
                }
                word => named == word && arguments.is_empty(),
            });
        for (index, line) in raw.split('\n').enumerate() {
            if index == 0 && directive {
                continue;
            }
            lines[2].push(line.trim().to_owned());
        }
    }
    lines
}
