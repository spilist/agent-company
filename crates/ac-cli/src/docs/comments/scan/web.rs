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

    pub(super) fn find_tag(&self, name: &str) -> usize {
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

    pub(super) fn script(&mut self, stop: Stop) {
        let mut holes: Vec<usize> = Vec::new();
        let mut depth = 1usize;
        let mut parens: Vec<u8> = Vec::new();
        let mut braces: Vec<bool> = Vec::new();
        let mut pending_control = false;
        let mut function_pending = false;
        let mut function_value = false;
        let mut function_body: Option<bool> = None;
        let mut class_pending: Option<bool> = None;
        let mut arrow_body = false;
        let mut regex_allowed = true;
        let mut expression_start = stop == Stop::Brace;
        let mut statement_start = stop != Stop::Brace;
        let mut label_candidate = false;
        let mut member_access = false;
        let mut line_start = stop != Stop::Brace;
        let mut export_pending = false;
        let mut default_export = false;
        let mut for_control = false;
        let mut declaring = false;
        let mut bound_await = false;
        let mut bound_yield = false;
        let mut bound_of = false;
        while self.at < self.bytes.len() {
            if stop == Stop::Tag && self.tag("</script") {
                return;
            }
            if self.starts("<!--") || (line_start && self.starts("-->")) {
                self.line_comment(false, true);
                line_start = false;
                continue;
            }
            if self.starts("//") {
                self.line_comment(false, true);
                continue;
            }
            if self.starts("/*") {
                self.block_comment("/*", "*/", false, false, true);
                continue;
            }
            if !self.bytes[self.at].is_ascii_whitespace() && self.bytes[self.at] != b'{' {
                arrow_body = false;
            }
            if self.starts("++") || self.starts("--") {
                self.at += 2;
                pending_control = false;
                regex_allowed = false;
                expression_start = false;
                statement_start = false;
                label_candidate = false;
                member_access = false;
                export_pending = false;
                default_export = false;
                continue;
            }
            if self.starts("=>") {
                self.at += 2;
                pending_control = false;
                arrow_body = true;
                regex_allowed = true;
                expression_start = false;
                statement_start = false;
                label_candidate = false;
                member_access = false;
                export_pending = false;
                default_export = false;
                continue;
            }
            if self.starts("...") {
                self.at += 3;
                pending_control = false;
                regex_allowed = true;
                expression_start = true;
                statement_start = false;
                label_candidate = false;
                member_access = false;
                export_pending = false;
                default_export = false;
                continue;
            }
            let byte = self.bytes[self.at];
            let member = member_access;
            let ident_start =
                byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$') || byte >= 0x80;
            if !byte.is_ascii_whitespace() {
                line_start = false;
                member_access = false;
                if !ident_start {
                    export_pending = false;
                    default_export = false;
                }
            }
            match byte {
                byte if byte.is_ascii_whitespace() => {
                    if byte == b'\n' {
                        line_start = true;
                    }
                    self.at += 1;
                }
                quote @ (b'"' | b'\'') => {
                    self.quoted(quote, true);
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                    statement_start = false;
                    label_candidate = false;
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
                    statement_start = false;
                    label_candidate = false;
                }
                byte if byte.is_ascii_alphabetic()
                    || matches!(byte, b'_' | b'$')
                    || byte >= 0x80 =>
                {
                    let start = self.at;
                    while self.at < self.bytes.len()
                        && (self.bytes[self.at].is_ascii_alphanumeric()
                            || matches!(self.bytes[self.at], b'_' | b'$')
                            || self.bytes[self.at] >= 0x80)
                    {
                        self.at += 1;
                    }
                    let word = &self.bytes[start..self.at];
                    let control = matches!(
                        word,
                        b"if" | b"while" | b"for" | b"with" | b"catch" | b"switch"
                    );
                    let await_control = pending_control && word == b"await";
                    let at_statement = statement_start;
                    let was_expression = expression_start;
                    let was_export = export_pending;
                    let was_default_export = default_export;
                    export_pending = false;
                    default_export = false;
                    let property_key =
                        matches!(self.next_non_space(), Some(b':' | b',' | b'}' | b'='));
                    let bound_name = declaring && matches!(word, b"await" | b"yield" | b"of");
                    if bound_name {
                        match word {
                            b"await" => bound_await = true,
                            b"yield" => bound_yield = true,
                            _ => bound_of = true,
                        }
                        declaring = false;
                    }
                    let declared = (word == b"await" && bound_await)
                        || (word == b"yield" && bound_yield)
                        || (word == b"of" && bound_of);
                    if member {
                        pending_control = false;
                        regex_allowed = false;
                        expression_start = false;
                        label_candidate = false;
                    } else if control {
                        pending_control = true;
                        for_control = word == b"for";
                        regex_allowed = false;
                        expression_start = false;
                        label_candidate = false;
                    } else if await_control {
                        pending_control = true;
                        regex_allowed = true;
                        expression_start = true;
                        label_candidate = false;
                    } else {
                        pending_control = false;
                        for_control = false;
                        let mut expression = !bound_name
                            && !declared
                            && (matches!(
                                word,
                                b"return"
                                    | b"typeof"
                                    | b"case"
                                    | b"in"
                                    | b"void"
                                    | b"delete"
                                    | b"throw"
                                    | b"yield"
                                    | b"await"
                                    | b"instanceof"
                                    | b"new"
                                    | b"default"
                                    | b"extends"
                            ) || (word == b"of" && parens.last() == Some(&4)));
                        let mut block = !bound_name
                            && matches!(
                                word,
                                b"else"
                                    | b"do"
                                    | b"try"
                                    | b"finally"
                                    | b"debugger"
                                    | b"break"
                                    | b"continue"
                            );
                        let function = !bound_name && !property_key && word == b"function";
                        let class = !bound_name && !property_key && word == b"class";
                        let mut async_prefix = !bound_name
                            && word == b"async"
                            && was_expression
                            && self.next_word_is_function();
                        if was_default_export && word == b"async" {
                            expression = false;
                            block = false;
                            async_prefix = false;
                            default_export = true;
                        }
                        let context = was_expression && !was_default_export;
                        if function {
                            function_pending = true;
                            function_value = context;
                        }
                        if class {
                            class_pending = Some(context);
                        }
                        if word == b"export" {
                            export_pending = true;
                        }
                        if word == b"default" && was_export {
                            default_export = true;
                        }
                        declaring = matches!(word, b"let" | b"const" | b"var");
                        regex_allowed = expression || block || function || class || async_prefix;
                        expression_start = expression || function || class || async_prefix;
                        label_candidate =
                            at_statement && !expression && !block && !function && !class;
                    }
                    statement_start = false;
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
                    statement_start = false;
                    label_candidate = false;
                }
                b'/' if regex_allowed => {
                    self.regex();
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                    statement_start = false;
                    label_candidate = false;
                }
                b'/' => {
                    self.at += 1;
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    statement_start = false;
                    label_candidate = false;
                }
                b'(' => {
                    let kind = if pending_control {
                        if for_control { 4 } else { 1 }
                    } else if function_pending {
                        function_pending = false;
                        if function_value { 2 } else { 3 }
                    } else {
                        0
                    };
                    parens.push(kind);
                    pending_control = false;
                    for_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    statement_start = false;
                    label_candidate = false;
                    self.at += 1;
                }
                b')' => {
                    let kind = parens.pop().unwrap_or(0);
                    if kind == 2 || kind == 3 {
                        function_body = Some(kind == 2);
                    }
                    pending_control = false;
                    regex_allowed = kind == 1 || kind == 4;
                    expression_start = false;
                    statement_start = kind == 1 || kind == 4;
                    label_candidate = false;
                    self.at += 1;
                }
                b'[' => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    statement_start = false;
                    label_candidate = false;
                    self.at += 1;
                }
                b']' => {
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                    statement_start = false;
                    label_candidate = false;
                    self.at += 1;
                }
                b'{' => {
                    let value =
                        class_pending.or(function_body).unwrap_or(expression_start) || arrow_body;
                    braces.push(value);
                    arrow_body = false;
                    function_body = None;
                    class_pending = None;
                    match holes.last_mut() {
                        Some(inner) => *inner += 1,
                        None => depth += 1,
                    }
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    statement_start = !value;
                    label_candidate = false;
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
                            statement_start = false;
                            label_candidate = false;
                        }
                        Some(inner) => {
                            *inner -= 1;
                            let object = braces.pop().unwrap_or(false);
                            regex_allowed = !object;
                            expression_start = false;
                            statement_start = !object;
                            pending_control = false;
                            label_candidate = false;
                        }
                        None => {
                            let object = braces.pop().unwrap_or(false);
                            regex_allowed = !object;
                            expression_start = false;
                            statement_start = !object;
                            pending_control = false;
                            label_candidate = false;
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
                    statement_start = false;
                    label_candidate = false;
                    self.at += 1;
                }
                b'.' => {
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                    statement_start = false;
                    label_candidate = false;
                    member_access = true;
                    self.at += 1;
                }
                b':' => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = !label_candidate;
                    statement_start = label_candidate;
                    label_candidate = false;
                    self.at += 1;
                }
                b';' => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = false;
                    statement_start = true;
                    label_candidate = false;
                    declaring = false;
                    self.at += 1;
                }
                b'#' if self.bytes.get(self.at + 1).is_some_and(|byte| {
                    byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$') || *byte >= 0x80
                }) =>
                {
                    pending_control = false;
                    regex_allowed = false;
                    expression_start = false;
                    statement_start = false;
                    label_candidate = false;
                    member_access = true;
                    self.at += 1;
                }
                b',' | b'?' | b'=' | b'+' | b'-' | b'*' | b'%' | b'<' | b'>' | b'&' | b'|'
                | b'^' | b'~' => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    statement_start = false;
                    label_candidate = false;
                    if byte == b'=' {
                        declaring = false;
                    }
                    self.at += 1;
                }
                _ => {
                    pending_control = false;
                    regex_allowed = true;
                    expression_start = true;
                    statement_start = false;
                    label_candidate = false;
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
}
