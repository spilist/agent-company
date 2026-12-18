use super::Scan;

impl Scan<'_> {
    pub(super) fn regex(&mut self) {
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

    pub(super) fn template(&mut self) -> bool {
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

    pub(super) fn next_non_space(&self) -> Option<u8> {
        self.bytes[self.at..]
            .iter()
            .find(|byte| !byte.is_ascii_whitespace())
            .copied()
    }

    pub(super) fn next_word_is_function(&self) -> bool {
        let mut at = self.at;
        while at < self.bytes.len() && self.bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        self.bytes
            .get(at..at + 8)
            .is_some_and(|word| word == b"function")
            && self.bytes.get(at + 8).is_none_or(|byte| {
                !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || *byte >= 0x80)
            })
    }
}
