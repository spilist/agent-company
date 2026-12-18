mod markup;
mod script;
mod shell;
mod web;

use super::KINDS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Rust,
    Script,
    Svelte,
    Html,
    Style,
    Lean,
    Tla,
    Model,
    Sql,
    Shell,
    Config,
    Toml,
}

pub fn lines(language: Language, text: &str, directives: &[String]) -> Vec<(usize, String)> {
    let mut scan = Scan {
        text,
        bytes: text.as_bytes(),
        at: 0,
        found: Vec::new(),
    };
    match language {
        Language::Rust => scan.rust(),
        Language::Script => scan.script(Stop::End),
        Language::Svelte => scan.svelte(),
        Language::Html => scan.html(),
        Language::Style => scan.style(text.len()),
        Language::Lean => scan.lean(),
        Language::Tla | Language::Model => scan.tla(),
        Language::Sql => scan.sql(),
        Language::Shell => scan.shell(),
        Language::Config => scan.config(),
        Language::Toml => scan.toml(),
    }
    let kind = |doc: bool| {
        let name = match (language, doc) {
            (Language::Rust, false) => "rust",
            (Language::Rust, true) => "rust-doc",
            (Language::Lean, false) => "lean",
            (Language::Lean, true) => "lean-doc",
            (Language::Tla | Language::Model, _) => "tla",
            (Language::Sql, _) => "sql",
            (Language::Shell, _) => "shell",
            (Language::Config | Language::Toml, _) => "config",
            _ => "web",
        };
        KINDS.iter().position(|kind| *kind == name).unwrap()
    };
    let mut found = Vec::new();
    for (from, to, doc, code) in scan.found {
        let comment = &text[from..to];
        let opener = ["///", "//", "/*", "<!--", "--", "/-", "\\*", "(*"]
            .into_iter()
            .find(|opener| comment.starts_with(opener))
            .unwrap_or("");
        let first = comment
            .strip_prefix(opener)
            .unwrap_or(comment)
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
        let rules = || {
            arguments.iter().enumerate().all(|(index, rule)| {
                let name = if index + 1 == arguments.len() {
                    Some(*rule)
                } else {
                    rule.strip_suffix(',')
                };
                name.is_some_and(name_ok)
            })
        };
        let svelte_rules = || arguments.iter().all(|rule| name_ok(rule));
        let directive = match language {
            Language::Script | Language::Svelte | Language::Html => {
                let allowed = match (opener, code) {
                    ("///", true) => named == "<reference",
                    ("<!--", false) => {
                        matches!(language, Language::Svelte) && named == "svelte-ignore"
                    }
                    ("//" | "/*", true) => named != "<reference" && named != "svelte-ignore",
                    _ => false,
                };
                allowed
                    && directives.iter().any(|word| match word.as_str() {
                        "<reference" => {
                            named == word && arguments.len() == 1 && arguments[0].contains("=\"")
                        }
                        "svelte-ignore" => named == word && svelte_rules(),
                        word if word.starts_with("oxlint-") => {
                            ["", "-line", "-next-line"]
                                .iter()
                                .any(|suffix| named.strip_suffix(suffix) == Some(word))
                                && rules()
                        }
                        word => named == word && arguments.is_empty(),
                    })
            }
            Language::Model => {
                from == 0
                    && comment.starts_with("\\* violates ")
                    && named == "violates"
                    && arguments.len() == 1
                    && !arguments[0].is_empty()
            }
            _ => false,
        };
        let kind = kind(doc);
        found.extend(
            comment
                .split('\n')
                .skip(usize::from(directive))
                .map(|line| (kind, line.trim().to_owned())),
        );
    }
    found
}

#[derive(Clone, Copy, PartialEq)]
enum Stop {
    End,
    Tag,
    Brace,
}

struct Scan<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    found: Vec<(usize, usize, bool, bool)>,
}

impl Scan<'_> {
    fn starts(&self, word: &str) -> bool {
        self.bytes[self.at..].starts_with(word.as_bytes())
    }

    fn find(&self, word: &str) -> usize {
        let word = word.as_bytes();
        self.bytes[self.at..]
            .windows(word.len())
            .position(|window| window == word)
            .map_or(self.bytes.len(), |offset| self.at + offset)
    }

    fn skip_past(&mut self, word: &str) {
        self.at = (self.find(word) + word.len()).min(self.bytes.len());
    }

    fn line_comment(&mut self, doc: bool, code: bool) {
        let end = self.find("\n");
        self.found.push((self.at, end, doc, code));
        self.at = end;
    }

    fn block_comment(&mut self, open: &str, close: &str, nested: bool, doc: bool, code: bool) {
        let from = self.at;
        self.at += open.len();
        let mut depth = 1usize;
        while self.at < self.bytes.len() && depth > 0 {
            if nested && self.starts(open) {
                depth += 1;
                self.at += open.len();
            } else if self.starts(close) {
                depth -= 1;
                self.at += close.len();
            } else {
                self.at += 1;
            }
        }
        self.found.push((from, self.at, doc, code));
    }

    fn quoted(&mut self, quote: u8, one_line: bool) {
        self.at += 1;
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b'\\' => self.at += 2,
                byte if byte == quote => {
                    self.at += 1;
                    return;
                }
                b'\n' if one_line => return,
                _ => self.at += 1,
            }
        }
        self.at = self.bytes.len();
    }

    fn at_attribute(&self) -> bool {
        if self.bytes.get(self.at) != Some(&b'#') {
            return false;
        }
        let mut at = self.at + 1;
        if self.bytes.get(at) == Some(&b'!') {
            at += 1;
        }
        while self
            .bytes
            .get(at)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            at += 1;
        }
        self.bytes.get(at) == Some(&b'[')
    }

    fn doc_attribute(&mut self) -> bool {
        let from = self.at;
        self.at += 1;
        if self.bytes.get(self.at) == Some(&b'!') {
            self.at += 1;
        }
        while self
            .bytes
            .get(self.at)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            self.at += 1;
        }
        let mut outside = Vec::new();
        let mut depth = 0usize;
        while self.at < self.bytes.len() {
            if self.rust_literal() {
                continue;
            }
            let byte = self.bytes[self.at];
            self.at += 1;
            match byte {
                b'[' => depth += 1,
                b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 {
                break;
            }
            if !byte.is_ascii_whitespace() {
                outside.push(byte);
            }
        }
        let prose = [b"doc=".as_slice(), b"reason="].iter().any(|word| {
            outside
                .windows(word.len() + 1)
                .any(|window| b"[(,".contains(&window[0]) && window[1..] == **word)
        });
        if prose {
            self.found.push((from, self.at, true, false));
        } else {
            self.at = from;
        }
        prose
    }

    fn rust_literal(&mut self) -> bool {
        if self.starts("\"") {
            let hashes = self.bytes[..self.at]
                .iter()
                .rev()
                .take_while(|&&byte| byte == b'#')
                .count();
            if self.at > hashes && self.bytes[self.at - hashes - 1] == b'r' {
                self.at += 1;
                self.skip_past(&format!("\"{}", "#".repeat(hashes)));
            } else {
                self.quoted(b'"', false);
            }
        } else if self.starts("'") {
            let mut inside = self.text[self.at + 1..].chars();
            let first = inside.next();
            if first == Some('\\') {
                self.quoted(b'\'', true);
            } else if inside.next() == Some('\'') {
                self.at += 2 + first.map_or(0, char::len_utf8);
            } else {
                self.at += 1;
            }
        } else {
            return false;
        }
        true
    }

    fn rust(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("//") {
                let doc = self.starts("//!") || (self.starts("///") && !self.starts("////"));
                self.line_comment(doc, false);
            } else if self.starts("/*") {
                let doc = self.starts("/*!")
                    || (self.starts("/**") && !self.starts("/***") && !self.starts("/**/"));
                self.block_comment("/*", "*/", true, doc, false);
            } else if self.at_attribute() && self.doc_attribute() {
                continue;
            } else if !self.rust_literal() {
                self.at += 1;
            }
        }
    }

    fn lean(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("--") {
                self.line_comment(false, false);
            } else if self.starts("/-") {
                let doc = self.starts("/--") || self.starts("/-!");
                self.block_comment("/-", "-/", true, doc, false);
            } else if self.starts("'\\") {
                self.quoted(b'\'', true);
            } else if self.starts("'\"'") {
                self.at += 3;
            } else if self.starts("s!\"") || self.starts("m!\"") || self.starts("f!\"") {
                self.lean_interpolated();
            } else if !self.starts("'") && self.rust_literal() {
                continue;
            } else {
                self.at += 1;
            }
        }
    }

    fn lean_interpolated(&mut self) {
        self.at += 3;
        let mut braces = 0usize;
        while self.at < self.bytes.len() {
            let byte = self.bytes[self.at];
            if braces == 0 {
                if byte == b'\\' {
                    self.at += 2;
                } else if byte == b'"' {
                    self.at += 1;
                    return;
                } else if byte == b'{' {
                    braces = 1;
                    self.at += 1;
                } else {
                    self.at += 1;
                }
            } else if self.starts("--") {
                self.line_comment(false, false);
            } else if self.starts("/-") {
                let doc = self.starts("/--") || self.starts("/-!");
                self.block_comment("/-", "-/", true, doc, false);
            } else if byte == b'"' {
                if !self.rust_literal() {
                    self.at += 1;
                }
            } else if self.starts("'\\") {
                self.quoted(b'\'', true);
            } else if byte == b'{' {
                braces += 1;
                self.at += 1;
            } else if byte == b'}' {
                braces -= 1;
                self.at += 1;
            } else {
                self.at += 1;
            }
        }
    }

    fn tla(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("\\*") {
                self.line_comment(false, false);
            } else if self.starts("(*") {
                self.block_comment("(*", "*)", true, false, false);
            } else if self.starts("\"") {
                self.quoted(b'"', true);
            } else {
                self.at += 1;
            }
        }
    }
}
