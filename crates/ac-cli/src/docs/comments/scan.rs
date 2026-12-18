use super::KINDS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Rust,
    Script,
    Svelte,
    Style,
    Lean,
    Tla,
    Model,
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
        Language::Style => scan.style(text.len()),
        Language::Lean => scan.lean(),
        Language::Tla | Language::Model => scan.tla(),
    }
    let kind = |doc: bool| {
        let name = match (language, doc) {
            (Language::Rust, false) => "rust",
            (Language::Rust, true) => "rust-doc",
            (Language::Lean, false) => "lean",
            (Language::Lean, true) => "lean-doc",
            (Language::Tla | Language::Model, _) => "tla",
            _ => "web",
        };
        KINDS.iter().position(|kind| *kind == name).unwrap()
    };
    let mut found = Vec::new();
    for (from, to, doc) in scan.found {
        let comment = &text[from..to];
        let first = comment
            .trim_start_matches(['/', '*', '<', '!', '-', '\\'])
            .lines()
            .next()
            .unwrap_or("");
        let mut words = first
            .split_whitespace()
            .map(|word| word.trim_end_matches("*/").trim_end_matches("-->"))
            .filter(|word| !word.is_empty() && *word != "/>");
        let named = words.next().unwrap_or("");
        let arguments: Vec<&str> = words.collect();
        let rules = || {
            arguments.iter().enumerate().all(|(index, rule)| {
                let name = if index + 1 == arguments.len() {
                    Some(*rule)
                } else {
                    rule.strip_suffix(',')
                };
                name.is_some_and(|name| {
                    !name.is_empty()
                        && name
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"_-/@".contains(&byte))
                })
            })
        };
        let directive = match language {
            Language::Script | Language::Svelte | Language::Style => {
                directives.iter().any(|word| match word.as_str() {
                    "<reference" => {
                        named == word && arguments.len() == 1 && arguments[0].contains("=\"")
                    }
                    "svelte-ignore" => named == word && rules(),
                    word if word.starts_with("oxlint-") => {
                        ["", "-line", "-next-line"]
                            .iter()
                            .any(|suffix| named.strip_suffix(suffix) == Some(word))
                            && rules()
                    }
                    word => named == word && arguments.is_empty(),
                })
            }
            Language::Model => named == "violates" && arguments.len() == 1,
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
    found: Vec<(usize, usize, bool)>,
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

    fn boundary(&self, at: usize, name: &str) -> bool {
        self.bytes
            .get(at + name.len())
            .is_none_or(|byte| byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/')
    }

    fn tag(&self, name: &str) -> bool {
        self.starts(name) && self.boundary(self.at, name)
    }

    fn find_tag(&self, name: &str) -> usize {
        let mut from = self.at;
        while from + name.len() <= self.bytes.len() {
            if self.bytes[from..].starts_with(name.as_bytes()) && self.boundary(from, name) {
                return from;
            }
            from += 1;
        }
        self.bytes.len()
    }

    fn skip_past(&mut self, word: &str) {
        self.at = (self.find(word) + word.len()).min(self.bytes.len());
    }

    fn line_comment(&mut self, doc: bool) {
        let end = self.find("\n");
        self.found.push((self.at, end, doc));
        self.at = end;
    }

    fn block_comment(&mut self, open: &str, close: &str, nested: bool, doc: bool) {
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
        self.found.push((from, self.at, doc));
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

    fn doc_attribute(&mut self) -> bool {
        let from = self.at;
        self.at += 1 + usize::from(self.bytes.get(self.at + 1) == Some(&b'!'));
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
            self.found.push((from, self.at, true));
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
                self.line_comment(doc);
            } else if self.starts("/*") {
                let doc = self.starts("/*!")
                    || (self.starts("/**") && !self.starts("/***") && !self.starts("/**/"));
                self.block_comment("/*", "*/", true, doc);
            } else if (self.starts("#[") || self.starts("#![")) && self.doc_attribute() {
                continue;
            } else if !self.rust_literal() {
                self.at += 1;
            }
        }
    }

    fn regex_may_start(&self) -> bool {
        let before = &self.bytes[..self.at];
        let end = before
            .iter()
            .rposition(|byte| !matches!(byte, b' ' | b'\t'))
            .map_or(0, |last| last + 1);
        let before = &before[..end];
        let Some(&last) = before.last() else {
            return true;
        };
        let asserted = before.len() > 1
            && last == b'!'
            && (before[before.len() - 2].is_ascii_alphanumeric()
                || b"_$)]".contains(&before[before.len() - 2]));
        if asserted || before.ends_with(b"++") || before.ends_with(b"--") {
            return false;
        }
        if last == b'\n' || b"(,=:[!&|?{};+-*%<>~^".contains(&last) {
            return true;
        }
        if last == b')' {
            let mut depth = 0usize;
            for (index, byte) in before.iter().enumerate().rev() {
                match byte {
                    b')' => depth += 1,
                    b'(' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            let open = &before[..index];
                            let end = open
                                .iter()
                                .rposition(|byte| !matches!(byte, b' ' | b'\t'))
                                .map_or(0, |last| last + 1);
                            let word = open[..end]
                                .rsplit(|byte| {
                                    !byte.is_ascii_alphanumeric() && *byte != b'_' && *byte != b'$'
                                })
                                .next()
                                .unwrap_or(b"");
                            return ["if", "while", "for", "with", "catch"]
                                .iter()
                                .any(|keyword| keyword.as_bytes() == word);
                        }
                    }
                    _ => {}
                }
            }
            return false;
        }
        let word = before
            .rsplit(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_' && *byte != b'$')
            .next()
            .unwrap_or(b"");
        [
            "return", "typeof", "case", "do", "else", "in", "of", "void", "delete", "throw",
        ]
        .iter()
        .any(|keyword| keyword.as_bytes() == word)
    }

    fn regex(&mut self) {
        self.at += 1;
        let mut class = false;
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b'\\' => self.at += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => {
                    self.at += 1;
                    return;
                }
                b'\n' => return,
                _ => {}
            }
            self.at += 1;
        }
    }

    fn template(&mut self) -> bool {
        while self.at < self.bytes.len() {
            if self.starts("\\") {
                self.at += 2;
            } else if self.starts("`") {
                self.at += 1;
                return false;
            } else if self.starts("${") {
                self.at += 2;
                return true;
            } else {
                self.at += 1;
            }
        }
        false
    }

    fn script(&mut self, stop: Stop) {
        let mut holes: Vec<usize> = Vec::new();
        let mut depth = 1usize;
        while self.at < self.bytes.len() {
            if stop == Stop::Tag && self.tag("</script") {
                return;
            }
            if self.starts("//") {
                self.line_comment(false);
                continue;
            }
            if self.starts("/*") {
                self.block_comment("/*", "*/", false, false);
                continue;
            }
            match self.bytes[self.at] {
                quote @ (b'"' | b'\'') => self.quoted(quote, true),
                b'`' => {
                    self.at += 1;
                    if self.template() {
                        holes.push(0);
                    }
                }
                b'{' => {
                    match holes.last_mut() {
                        Some(inner) => *inner += 1,
                        None => depth += 1,
                    }
                    self.at += 1;
                }
                b'}' => {
                    self.at += 1;
                    match holes.last_mut() {
                        Some(0) => {
                            holes.pop();
                            if self.template() {
                                holes.push(0);
                            }
                        }
                        Some(inner) => *inner -= 1,
                        None => {
                            depth = depth.saturating_sub(1);
                            if stop == Stop::Brace && depth == 0 {
                                return;
                            }
                        }
                    }
                }
                b'/' if self.regex_may_start() => self.regex(),
                _ => self.at += 1,
            }
        }
    }

    fn style(&mut self, end: usize) {
        while self.at < end {
            if self.starts("/*") {
                self.block_comment("/*", "*/", false, false);
            } else if let quote @ (b'"' | b'\'') = self.bytes[self.at] {
                self.quoted(quote, true);
            } else {
                self.at += 1;
            }
        }
    }

    fn svelte(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("<!--") {
                let from = self.at;
                self.skip_past("-->");
                self.found.push((from, self.at, false));
            } else if self.tag("<script") {
                self.skip_past(">");
                self.script(Stop::Tag);
            } else if self.tag("<style") {
                self.skip_past(">");
                self.style(self.find_tag("</style"));
            } else if self.starts("{") {
                self.at += 1 + usize::from(
                    self.bytes
                        .get(self.at + 1)
                        .is_some_and(|byte| b"#/:@".contains(byte)),
                );
                self.script(Stop::Brace);
            } else {
                self.at += 1;
            }
        }
    }

    fn lean(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("--") {
                self.line_comment(false);
            } else if self.starts("/-") {
                let doc = self.starts("/--") || self.starts("/-!");
                self.block_comment("/-", "-/", true, doc);
            } else if self.starts("'\\") {
                self.quoted(b'\'', true);
            } else if self.starts("'\"'") {
                self.at += 3;
            } else if !self.starts("'") && self.rust_literal() {
                continue;
            } else {
                self.at += 1;
            }
        }
    }

    fn tla(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("\\*") {
                self.line_comment(false);
            } else if self.starts("(*") {
                self.block_comment("(*", "*)", true, false);
            } else if self.starts("\"") {
                self.quoted(b'"', true);
            } else {
                self.at += 1;
            }
        }
    }
}
