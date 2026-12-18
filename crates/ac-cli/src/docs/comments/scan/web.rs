use super::{Scan, Stop};

fn trimmed_end(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|byte| !matches!(byte, b' ' | b'\t'))
        .map_or(0, |last| last + 1);
    &bytes[..end]
}

fn last_word(bytes: &[u8]) -> &[u8] {
    bytes
        .rsplit(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_' && *byte != b'$')
        .find(|word| !word.is_empty())
        .unwrap_or(b"")
}

fn brace_object(before: &[u8]) -> bool {
    let mut depth = 0usize;
    for index in (0..before.len()).rev() {
        match before[index] {
            b'}' => depth += 1,
            b'{' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let open = trimmed_end(&before[..index]);
                    let Some(&last) = open.last() else {
                        return false;
                    };
                    if b"=([,:?".contains(&last) {
                        return true;
                    }
                    if last == b'>' && open.len() > 1 && open[open.len() - 2] == b'=' {
                        return false;
                    }
                    let word = last_word(open);
                    return ["return", "yield", "await", "case", "throw"]
                        .iter()
                        .any(|keyword| keyword.as_bytes() == word);
                }
            }
            _ => {}
        }
    }
    false
}

impl Scan<'_> {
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

    fn regex_may_start(&self) -> bool {
        let before = trimmed_end(&self.bytes[..self.at]);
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
        if last == b'}' {
            return !brace_object(before);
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
                            let open = trimmed_end(&before[..index]);
                            let word = last_word(open);
                            let control = ["if", "while", "for", "with", "catch"]
                                .iter()
                                .any(|keyword| keyword.as_bytes() == word)
                                || (word == b"await"
                                    && last_word(&open[..open.len().saturating_sub(word.len())])
                                        == b"for");
                            return control;
                        }
                    }
                    _ => {}
                }
            }
            return false;
        }
        let word = last_word(before);
        [
            "return",
            "typeof",
            "case",
            "do",
            "else",
            "in",
            "of",
            "void",
            "delete",
            "throw",
            "yield",
            "await",
            "instanceof",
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

    pub(super) fn script(&mut self, stop: Stop) {
        let mut holes: Vec<usize> = Vec::new();
        let mut depth = 1usize;
        while self.at < self.bytes.len() {
            if stop == Stop::Tag && self.tag("</script") {
                return;
            }
            if self.starts("//") {
                self.line_comment(false, true);
                continue;
            }
            if self.starts("/*") {
                self.block_comment("/*", "*/", false, false, true);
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

    pub(super) fn style(&mut self, end: usize) {
        while self.at < end {
            if self.starts("/*") {
                self.block_comment("/*", "*/", false, false, false);
            } else if let quote @ (b'"' | b'\'') = self.bytes[self.at] {
                self.quoted(quote, true);
            } else {
                self.at += 1;
            }
        }
    }

    fn markup_tag_end(&mut self) {
        let mut quote = 0u8;
        while self.at < self.bytes.len() {
            let byte = self.bytes[self.at];
            self.at += 1;
            if quote != 0 {
                if byte == quote {
                    quote = 0;
                }
            } else if byte == b'"' || byte == b'\'' {
                quote = byte;
            } else if byte == b'>' {
                return;
            }
        }
    }

    pub(super) fn svelte(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("<!--") {
                let from = self.at;
                self.skip_past("-->");
                self.found.push((from, self.at, false, false));
            } else if self.starts("</") || self.starts("<!") {
                self.markup_tag_end();
            } else if self.bytes[self.at] == b'<'
                && self
                    .bytes
                    .get(self.at + 1)
                    .is_some_and(|byte| byte.is_ascii_alphabetic())
            {
                let start = self.at + 1;
                let end = self.bytes[start..]
                    .iter()
                    .position(|byte| {
                        !byte.is_ascii_alphanumeric() && *byte != b'-' && *byte != b':'
                    })
                    .map_or(self.bytes.len(), |offset| start + offset);
                let name = &self.bytes[start..end];
                let script = name == b"script";
                let style = name == b"style";
                self.markup_tag_end();
                if script {
                    self.script(Stop::Tag);
                } else if style {
                    self.style(self.find_tag("</style"));
                }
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
}
