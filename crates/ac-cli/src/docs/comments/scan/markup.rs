use super::{Scan, Stop};

impl Scan<'_> {
    fn name_before_eq(&self, eq: usize) -> Vec<u8> {
        let mut end = eq;
        while end > 0 && self.bytes[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        let mut start = end;
        while start > 0
            && (self.bytes[start - 1].is_ascii_alphanumeric()
                || matches!(self.bytes[start - 1], b'-' | b'_' | b':'))
        {
            start -= 1;
        }
        self.bytes[start..end]
            .iter()
            .map(u8::to_ascii_lowercase)
            .collect()
    }

    fn attribute_name(&self) -> Vec<u8> {
        let mut eq = self.at;
        while eq > 0 && self.bytes[eq - 1].is_ascii_whitespace() {
            eq -= 1;
        }
        if eq > 0 && self.bytes[eq - 1] == b'=' {
            self.name_before_eq(eq - 1)
        } else {
            Vec::new()
        }
    }

    fn attribute_kind(attribute: &[u8]) -> u8 {
        if attribute == b"style" {
            1
        } else if attribute.starts_with(b"on") {
            2
        } else {
            0
        }
    }

    fn scan_attribute_literal(kind: u8, literal: &str) -> Vec<(usize, usize, bool, bool)> {
        let mut inner = Scan {
            text: literal,
            bytes: literal.as_bytes(),
            at: 0,
            found: Vec::new(),
        };
        if kind == 1 {
            inner.style(literal.len());
        } else {
            inner.script(Stop::End);
        }
        inner.found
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
            } else if byte == b'=' {
                let attribute = self.name_before_eq(self.at);
                let kind = Self::attribute_kind(&attribute);
                let mut start = self.at + 1;
                while start < self.bytes.len() && self.bytes[start].is_ascii_whitespace() {
                    start += 1;
                }
                if kind != 0
                    && start < self.bytes.len()
                    && !matches!(self.bytes[start], b'"' | b'\'' | b'{')
                {
                    let end = self.bytes[start..]
                        .iter()
                        .position(|byte| byte.is_ascii_whitespace() || *byte == b'>')
                        .map_or(self.bytes.len(), |offset| start + offset);
                    let found = Self::scan_attribute_literal(kind, &self.text[start..end]);
                    for (from, to, doc, code) in found {
                        self.found.push((start + from, start + to, doc, code));
                    }
                    self.at = end;
                } else {
                    self.at += 1;
                }
            } else if byte == b'"' || byte == b'\'' {
                let attribute = self.attribute_name();
                let kind = Self::attribute_kind(&attribute);
                let close = self.bytes[self.at + 1..]
                    .iter()
                    .position(|current| *current == byte)
                    .map(|offset| self.at + 1 + offset);
                if kind != 0 && close.is_some() {
                    let close = close.unwrap_or(self.at);
                    let value_start = self.at + 1;
                    let literal = &self.text[value_start..close];
                    if expressions && literal.contains('{') {
                        quote = byte;
                        self.at += 1;
                    } else {
                        let found = Self::scan_attribute_literal(kind, literal);
                        for (from, to, doc, code) in found {
                            self.found
                                .push((value_start + from, value_start + to, doc, code));
                        }
                        self.at = close + 1;
                    }
                } else {
                    quote = byte;
                    self.at += 1;
                }
            } else if byte == b'>' {
                self.at += 1;
                return;
            } else {
                self.at += 1;
            }
        }
    }

    pub(super) fn svelte(&mut self) {
        self.markup(true);
    }

    pub(super) fn html(&mut self) {
        self.markup(false);
    }

    fn markup(&mut self, svelte: bool) {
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
                self.markup_tag(svelte);
                if script {
                    self.script(Stop::Tag);
                } else if style {
                    self.style(self.find_tag("</style"));
                }
            } else if svelte && self.starts("{") {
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
