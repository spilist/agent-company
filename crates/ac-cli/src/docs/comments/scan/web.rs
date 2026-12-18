use super::{Scan, Stop};

impl Scan<'_> {
    fn boundary(&self, at: usize, name: &str) -> bool {
        self.bytes
            .get(at + name.len())
            .is_none_or(|byte| byte.is_ascii_whitespace() || *byte == b'>' || *byte == b'/')
    }

    fn tag(&self, name: &str) -> bool {
        self.bytes[self.at..]
            .get(..name.len())
            .is_some_and(|bytes| bytes.eq_ignore_ascii_case(name.as_bytes()))
            && self.boundary(self.at, name)
    }

    fn find_tag(&self, name: &str) -> usize {
        let bytes = name.as_bytes();
        let mut from = self.at;
        while from + bytes.len() <= self.bytes.len() {
            if self.bytes[from..from + bytes.len()].eq_ignore_ascii_case(bytes)
                && self.boundary(from, name)
            {
                return from;
            }
            from += 1;
        }
        self.bytes.len()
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
        let mut parens: Vec<bool> = Vec::new();
        let mut braces: Vec<bool> = Vec::new();
        let mut pending_control = false;
        let mut regex_allowed = true;
        let mut expression_start = true;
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
            if self.starts("++") || self.starts("--") {
                self.at += 2;
                pending_control = false;
                regex_allowed = false;
                expression_start = false;
                continue;
            }
            if self.starts("=>") {
                self.at += 2;
                pending_control = false;
                regex_allowed = true;
                expression_start = false;
                continue;
            }
            if self.starts("...") {
                self.at += 3;
                pending_control = false;
                regex_allowed = true;
                expression_start = true;
                continue;
            }
            let byte = self.bytes[self.at];
            match byte {
                byte if byte.is_ascii_whitespace() => self.at += 1,
                quote @ (b'"' | b'\'') => {
                    self.quoted(quote, true);
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                }
                b'`' => {
                    self.at += 1;
                    if self.template() {
                        holes.push(0);
                        regex_allowed = true;
                        expression_start = true;
                    } else {
                        regex_allowed = false;
                        expression_start = false;
                    }
                    pending_control = false;
                }
                byte if byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' => {
                    let start = self.at;
                    while self.at < self.bytes.len()
                        && (self.bytes[self.at].is_ascii_alphanumeric()
                            || matches!(self.bytes[self.at], b'_' | b'$'))
                    {
                        self.at += 1;
                    }
                    let word = &self.bytes[start..self.at];
                    let control = matches!(
                        word,
                        b"if" | b"while" | b"for" | b"with" | b"catch" | b"switch"
                    );
                    let await_control = pending_control && word == b"await";
                    if control {
                        pending_control = true;
                        regex_allowed = false;
                        expression_start = false;
                    } else if await_control {
                        pending_control = true;
                        regex_allowed = true;
                        expression_start = true;
                    } else {
                        pending_control = false;
                        let expression = matches!(
                            word,
                            b"return"
                                | b"typeof"
                                | b"case"
                                | b"in"
                                | b"of"
                                | b"void"
                                | b"delete"
                                | b"throw"
                                | b"yield"
                                | b"await"
                                | b"instanceof"
                                | b"new"
                        );
                        let block = matches!(word, b"else" | b"do" | b"try" | b"finally");
                        regex_allowed = expression || block;
                        expression_start = expression;
                    }
                }
                byte if byte.is_ascii_digit() => {
                    while self.at < self.bytes.len()
                        && (self.bytes[self.at].is_ascii_alphanumeric()
                            || matches!(self.bytes[self.at], b'.' | b'_'))
                    {
                        self.at += 1;
                    }
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                }
                b'/' if regex_allowed => {
                    self.regex();
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                }
                b'/' => {
                    self.at += 1;
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                }
                b'(' => {
                    parens.push(pending_control);
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    self.at += 1;
                }
                b')' => {
                    let control = parens.pop().unwrap_or(false);
                    pending_control = false;
                    regex_allowed = control;
                    expression_start = false;
                    self.at += 1;
                }
                b'[' => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    self.at += 1;
                }
                b']' => {
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                    self.at += 1;
                }
                b'{' => {
                    braces.push(expression_start);
                    match holes.last_mut() {
                        Some(inner) => *inner += 1,
                        None => depth += 1,
                    }
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    self.at += 1;
                }
                b'}' => {
                    self.at += 1;
                    match holes.last_mut() {
                        Some(0) => {
                            holes.pop();
                            if self.template() {
                                holes.push(0);
                                regex_allowed = true;
                                expression_start = true;
                            } else {
                                regex_allowed = false;
                                expression_start = false;
                            }
                            pending_control = false;
                        }
                        Some(inner) => {
                            *inner -= 1;
                            let object = braces.pop().unwrap_or(false);
                            regex_allowed = !object;
                            expression_start = false;
                            pending_control = false;
                        }
                        None => {
                            let object = braces.pop().unwrap_or(false);
                            regex_allowed = !object;
                            expression_start = false;
                            pending_control = false;
                            depth = depth.saturating_sub(1);
                            if stop == Stop::Brace && depth == 0 {
                                return;
                            }
                        }
                    }
                }
                b'!' => {
                    let postfix = !regex_allowed;
                    pending_control = false;
                    regex_allowed = !postfix;
                    expression_start = !postfix;
                    self.at += 1;
                }
                b'.' => {
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                    self.at += 1;
                }
                b';' | b',' | b':' | b'?' | b'=' | b'+' | b'-' | b'*' | b'%' | b'<' | b'>'
                | b'&' | b'|' | b'^' | b'~' => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    self.at += 1;
                }
                _ => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    self.at += 1;
                }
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

    fn markup_tag(&mut self, expressions: bool) {
        let mut quote = 0u8;
        while self.at < self.bytes.len() {
            let byte = self.bytes[self.at];
            if expressions && byte == b'{' {
                self.at += 1 + usize::from(
                    self.bytes
                        .get(self.at + 1)
                        .is_some_and(|byte| b"#/:@".contains(byte)),
                );
                self.script(Stop::Brace);
            } else if quote != 0 {
                self.at += 1;
                if byte == quote {
                    quote = 0;
                }
            } else if byte == b'"' || byte == b'\'' {
                quote = byte;
                self.at += 1;
            } else if byte == b'>' {
                self.at += 1;
                return;
            } else {
                self.at += 1;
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
                self.markup_tag(false);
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
                let script = name.eq_ignore_ascii_case(b"script");
                let style = name.eq_ignore_ascii_case(b"style");
                self.markup_tag(true);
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
