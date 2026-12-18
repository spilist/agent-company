use super::{Scan, Stop};

impl Scan<'_> {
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
