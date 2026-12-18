use super::Scan;

fn yaml_quote_starts(bytes: &[u8], line_start: usize, quote: usize) -> bool {
    let mut index = quote;
    while index > line_start && matches!(bytes[index - 1], b' ' | b'\t') {
        index -= 1;
    }
    index == line_start || matches!(bytes[index - 1], b':' | b'-' | b'?' | b'[' | b'{' | b',')
}

fn dollar_tag(bytes: &[u8]) -> Option<usize> {
    if bytes.first() != Some(&b'$') {
        return None;
    }
    let end = bytes
        .iter()
        .skip(1)
        .position(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_'))
        .map(|index| index + 1)?;
    (bytes.get(end) == Some(&b'$')).then_some(end + 1)
}

impl Scan<'_> {
    fn sql_quoted(&mut self, quote: u8) {
        self.at += 1;
        while self.at < self.bytes.len() {
            if self.bytes[self.at] == quote {
                self.at += 1;
                if self.bytes.get(self.at) == Some(&quote) {
                    self.at += 1;
                } else {
                    return;
                }
            } else {
                self.at += 1;
            }
        }
    }

    fn sql_escape_quoted(&mut self) {
        self.at += 1;
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b'\\' => self.at += 2,
                b'\'' => {
                    if self.bytes.get(self.at + 1) == Some(&b'\'') {
                        self.at += 2;
                    } else {
                        self.at += 1;
                        return;
                    }
                }
                _ => self.at += 1,
            }
        }
    }

    fn shell_quoted(&mut self, quote: u8) {
        self.at += 1;
        while self.at < self.bytes.len() {
            let byte = self.bytes[self.at];
            if quote == b'"' && byte == b'\\' {
                self.at += 2;
            } else if quote == b'"' && self.starts("$(") {
                self.at += 2;
                self.shell_embedded(b')');
            } else if quote == b'"' && byte == b'`' {
                self.at += 1;
                self.shell_embedded(b'`');
            } else if byte == quote {
                self.at += 1;
                return;
            } else {
                self.at += 1;
            }
        }
    }

    fn shell_embedded(&mut self, close: u8) {
        let mut depth = if close == b')' { 1usize } else { 0 };
        while self.at < self.bytes.len() {
            let byte = self.bytes[self.at];
            if close == b'`' && byte == b'`' {
                self.at += 1;
                return;
            }
            if byte == b'\\' {
                self.at += 2;
            } else if self.starts("$'") {
                self.at += 1;
                self.shell_ansi_quoted();
            } else if byte == b'"' || byte == b'\'' {
                self.shell_quoted(byte);
            } else if byte == b'`' && close == b')' {
                self.at += 1;
                self.shell_embedded(b'`');
            } else if close == b')' && byte == b'(' {
                depth += 1;
                self.at += 1;
            } else if close == b')' && byte == b')' {
                depth -= 1;
                self.at += 1;
                if depth == 0 {
                    return;
                }
            } else if byte == b'#'
                && (self.at == 0
                    || matches!(
                        self.bytes[self.at - 1],
                        b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'(' | b')' | b'`'
                    ))
            {
                self.line_comment(false, false);
            } else {
                self.at += 1;
            }
        }
    }

    fn shell_ansi_quoted(&mut self) {
        self.at += 1;
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b'\\' => self.at += 2,
                b'\'' => {
                    self.at += 1;
                    return;
                }
                _ => self.at += 1,
            }
        }
    }

    pub(super) fn sql(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("--") {
                self.line_comment(false, false);
            } else if self.starts("/*") {
                self.block_comment("/*", "*/", true, false, false);
            } else if matches!(self.bytes[self.at], b'E' | b'e')
                && self.bytes.get(self.at + 1) == Some(&b'\'')
            {
                self.at += 1;
                self.sql_escape_quoted();
            } else if let quote @ (b'"' | b'\'') = self.bytes[self.at] {
                self.sql_quoted(quote);
            } else if self.bytes[self.at] == b'$' {
                if let Some(length) = dollar_tag(&self.bytes[self.at..]) {
                    let tag = self.bytes[self.at..self.at + length].to_vec();
                    self.at += length;
                    while self.at < self.bytes.len() {
                        if self.bytes[self.at..].starts_with(&tag) {
                            self.at += length;
                            break;
                        }
                        self.at += 1;
                    }
                } else {
                    self.at += 1;
                }
            } else {
                self.at += 1;
            }
        }
    }

    pub(super) fn shell(&mut self) {
        let mut heredoc: Option<(Vec<u8>, bool)> = None;
        let mut pending_heredoc: Option<(Vec<u8>, bool)> = None;
        let mut arithmetic = 0usize;
        while self.at < self.bytes.len() {
            if let Some((delim, strip)) = heredoc.clone() {
                let end = self.find("\n");
                let mut line = &self.bytes[self.at..end];
                if strip {
                    while let Some(rest) = line.strip_prefix(b"\t") {
                        line = rest;
                    }
                }
                if line == delim.as_slice() {
                    heredoc = None;
                }
                self.at = (end + 1).min(self.bytes.len());
                continue;
            }
            if arithmetic == 0 && self.starts("$((") {
                self.at += 3;
                arithmetic = 2;
            } else if arithmetic == 0 && self.starts("((") {
                self.at += 2;
                arithmetic = 2;
            } else if arithmetic > 0 {
                let byte = self.bytes[self.at];
                if byte == b'(' {
                    arithmetic += 1;
                    self.at += 1;
                } else if byte == b')' {
                    arithmetic -= 1;
                    self.at += 1;
                } else if byte == b'#'
                    && (self.at == 0
                        || matches!(
                            self.bytes[self.at - 1],
                            b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'(' | b')' | b'`'
                        ))
                {
                    self.line_comment(false, false);
                } else if byte == b'"' || byte == b'\'' {
                    self.shell_quoted(byte);
                } else {
                    self.at += 1;
                }
            } else if self.at == 0 && self.starts("#!") {
                self.at = self.find("\n");
            } else if self.starts("<<<") {
                self.at += 3;
            } else if self.starts("<<") {
                self.at += 2;
                let strip = self.starts("-");
                if strip {
                    self.at += 1;
                }
                while self
                    .bytes
                    .get(self.at)
                    .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
                {
                    self.at += 1;
                }
                let mut delim = Vec::new();
                while self.at < self.bytes.len()
                    && !matches!(
                        self.bytes[self.at],
                        b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'<' | b'>' | b'(' | b')'
                    )
                {
                    if self.starts("$'") {
                        self.at += 2;
                        while self.at < self.bytes.len() && self.bytes[self.at] != b'\'' {
                            if self.bytes[self.at] == b'\\' {
                                self.at += 1;
                                if self.at < self.bytes.len() {
                                    delim.push(self.bytes[self.at]);
                                    self.at += 1;
                                }
                            } else {
                                delim.push(self.bytes[self.at]);
                                self.at += 1;
                            }
                        }
                        if self.at < self.bytes.len() {
                            self.at += 1;
                        }
                        continue;
                    }
                    let byte = self.bytes[self.at];
                    if byte == b'\'' || byte == b'"' {
                        let quote = byte;
                        self.at += 1;
                        while self.at < self.bytes.len() && self.bytes[self.at] != quote {
                            delim.push(self.bytes[self.at]);
                            self.at += 1;
                        }
                        if self.at < self.bytes.len() {
                            self.at += 1;
                        }
                    } else if byte == b'\\' {
                        self.at += 1;
                        if self.at < self.bytes.len() {
                            delim.push(self.bytes[self.at]);
                            self.at += 1;
                        }
                    } else {
                        delim.push(byte);
                        self.at += 1;
                    }
                }
                if !delim.is_empty() {
                    pending_heredoc = Some((delim, strip));
                }
            } else if self.starts("#")
                && (self.at == 0
                    || matches!(
                        self.bytes[self.at - 1],
                        b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'(' | b')' | b'`'
                    ))
            {
                self.line_comment(false, false);
            } else if self.starts("$'") {
                self.at += 1;
                self.shell_ansi_quoted();
            } else if let quote @ (b'"' | b'\'') = self.bytes[self.at] {
                self.shell_quoted(quote);
            } else if self.starts("\\") {
                self.at += 2;
            } else if self.starts("\n") {
                self.at += 1;
                if heredoc.is_none() {
                    heredoc = pending_heredoc.take();
                }
            } else {
                self.at += 1;
            }
        }
    }

    pub(super) fn config(&mut self) {
        let mut block_scalar: Option<(usize, usize)> = None;
        let mut quote = 0u8;
        while self.at < self.bytes.len() {
            let end = self.find("\n");
            let line = &self.bytes[self.at..end];
            let indent = line.iter().take_while(|byte| **byte == b' ').count();
            if quote == 0 {
                match block_scalar {
                    Some(_) if line.iter().all(|byte| byte.is_ascii_whitespace()) => {
                        self.at = (end + 1).min(self.bytes.len());
                        continue;
                    }
                    Some((header, content)) => {
                        let level = if content == usize::MAX {
                            indent
                        } else {
                            content
                        };
                        if indent > header && indent >= level {
                            block_scalar = Some((header, level));
                            self.at = (end + 1).min(self.bytes.len());
                            continue;
                        }
                        block_scalar = None;
                    }
                    None => {}
                }
            }
            let start = self.at;
            let mut index = start;
            let mut block_indicator = None;
            while index < end {
                let byte = self.bytes[index];
                if quote != 0 {
                    if quote == b'"' && byte == b'\\' {
                        index += 1;
                    } else if byte == quote {
                        quote = 0;
                    }
                    index += 1;
                    continue;
                }
                if byte == b'"' || byte == b'\'' {
                    if yaml_quote_starts(self.bytes, start, index) {
                        quote = byte;
                    }
                    index += 1;
                    continue;
                }
                if byte == b'#' && (index == start || self.bytes[index - 1].is_ascii_whitespace()) {
                    self.found.push((index, end, false, false));
                    break;
                }
                if byte == b'|' || byte == b'>' {
                    let prefix = &line[..index - start];
                    let tail = &line[index + 1 - start..];
                    let head = tail.split(|byte| *byte == b'#').next().unwrap_or(tail);
                    if (prefix.contains(&b':')
                        || prefix
                            .iter()
                            .all(|byte| byte.is_ascii_whitespace() || *byte == b'-'))
                        && head.iter().all(|byte| {
                            byte.is_ascii_whitespace() || matches!(byte, b'+' | b'-' | b'0'..=b'9')
                        })
                    {
                        let explicit = head
                            .iter()
                            .find(|byte| byte.is_ascii_digit())
                            .map_or(usize::MAX, |digit| indent + usize::from(*digit - b'0'));
                        block_indicator = Some((indent, explicit));
                    }
                }
                index += 1;
            }
            if let Some(block) = block_indicator {
                block_scalar = Some(block);
            }
            self.at = (end + 1).min(self.bytes.len());
        }
    }

    pub(super) fn toml(&mut self) {
        while self.at < self.bytes.len() {
            if self.starts("\"\"\"") || self.starts("'''") {
                let quote = self.bytes[self.at];
                self.at += 3;
                while self.at < self.bytes.len() {
                    if quote == b'"' && self.bytes[self.at] == b'\\' {
                        self.at += 2;
                    } else if self.bytes[self.at..].starts_with(&[quote, quote, quote]) {
                        self.at += 3;
                        break;
                    } else {
                        self.at += 1;
                    }
                }
            } else if self.bytes[self.at] == b'"' || self.bytes[self.at] == b'\'' {
                let quote = self.bytes[self.at];
                self.at += 1;
                while self.at < self.bytes.len() {
                    let byte = self.bytes[self.at];
                    if quote == b'"' && byte == b'\\' {
                        self.at += 2;
                    } else if byte == quote || byte == b'\n' {
                        self.at += 1;
                        break;
                    } else {
                        self.at += 1;
                    }
                }
            } else if self.bytes[self.at] == b'#' {
                self.line_comment(false, false);
            } else {
                self.at += 1;
            }
        }
    }
}
