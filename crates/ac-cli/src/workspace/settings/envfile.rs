/// Read one value with EnvironmentFile quoting, without executing the file.
/// The scanner also consumes other assignments so their multiline values
/// cannot be mistaken for new settings.
pub(in crate::workspace) fn environment_value(text: &str, wanted: &str) -> Option<String> {
    #[derive(Clone, Copy)]
    enum Mode {
        Key,
        Before,
        Bare,
        Single,
        Double,
        BareEscape,
        DoubleEscape,
        Comment,
    }
    fn space(c: char) -> bool {
        matches!(c, ' ' | '\t' | '\r')
    }
    fn commit(key: &str, value: &str, wanted: &str, found: &mut Option<String>) {
        if key.trim_matches(space) == wanted {
            *found = Some(value.to_owned());
        }
    }
    let mut mode = Mode::Key;
    let (mut key, mut value) = (String::new(), String::new());
    let mut trailing = None;
    let mut found = None;
    for c in text.chars() {
        match mode {
            Mode::Key => match c {
                '\n' | '\r' => key.clear(),
                '#' | ';' if key.is_empty() => mode = Mode::Comment,
                '=' if !key.is_empty() => mode = Mode::Before,
                c if key.is_empty() && space(c) => (),
                _ => key.push(c),
            },
            Mode::Before => match c {
                '\n' | '\r' => {
                    commit(&key, &value, wanted, &mut found);
                    key.clear();
                    value.clear();
                    mode = Mode::Key;
                }
                '\'' => mode = Mode::Single,
                '"' => mode = Mode::Double,
                '\\' => {
                    trailing = None;
                    mode = Mode::BareEscape;
                }
                c if space(c) => (),
                _ => {
                    value.push(c);
                    trailing = None;
                    mode = Mode::Bare;
                }
            },
            Mode::Bare => match c {
                '\n' | '\r' => {
                    if let Some(i) = trailing.take() {
                        value.truncate(i);
                    }
                    commit(&key, &value, wanted, &mut found);
                    key.clear();
                    value.clear();
                    mode = Mode::Key;
                }
                '\\' => {
                    trailing = None;
                    mode = Mode::BareEscape;
                }
                _ => {
                    if space(c) {
                        if trailing.is_none() {
                            trailing = Some(value.len());
                        }
                    } else {
                        trailing = None;
                    }
                    value.push(c);
                }
            },
            Mode::Single => {
                if c == '\'' {
                    mode = Mode::Before;
                } else {
                    value.push(c);
                }
            }
            Mode::Double => match c {
                '"' => mode = Mode::Before,
                '\\' => mode = Mode::DoubleEscape,
                _ => value.push(c),
            },
            Mode::BareEscape => {
                if !matches!(c, '\n' | '\r') {
                    value.push(c);
                }
                mode = Mode::Bare;
            }
            Mode::DoubleEscape => {
                if matches!(c, '"' | '\\' | '$' | '`') {
                    value.push(c);
                } else if c != '\n' {
                    value.push('\\');
                    value.push(c);
                }
                mode = Mode::Double;
            }
            Mode::Comment => {
                if matches!(c, '\n' | '\r') {
                    mode = Mode::Key;
                }
            }
        }
    }
    if matches!(
        mode,
        Mode::Before
            | Mode::Bare
            | Mode::Single
            | Mode::Double
            | Mode::BareEscape
            | Mode::DoubleEscape
    ) {
        if matches!(mode, Mode::Bare)
            && let Some(i) = trailing
        {
            value.truncate(i);
        }
        commit(&key, &value, wanted, &mut found);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_value_matches_quoted_origin_rules_without_evaluation() {
        let cases = [
            ("AC_PERF_ORIGIN=ws-task\n", Some("ws-task")),
            ("AC_PERF_ORIGIN='ws-task'\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-task\"\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-\"'task'\r\n", Some("ws-task")),
            ("# comment\rAC_PERF_ORIGIN=ws-task\r", Some("ws-task")),
            ("OTHER=x\rAC_PERF_ORIGIN=ws-task\n", Some("ws-task")),
            (
                "AC_PERF_ORIGIN=wrong\rAC_PERF_ORIGIN=ws-task\r",
                Some("ws-task"),
            ),
            ("AC_PERF_ORIGIN=ws-\\\rtask\r", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-\\\r\ntask\"\n", Some("ws-\\\r\ntask")),
            ("AC_PERF_ORIGIN=ws-\"task\"\n", Some("ws-\"task\"")),
            ("AC_PERF_ORIGIN=ws\\-task\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=\"ws-\\\ntask\"\n", Some("ws-task")),
            ("AC_PERF_ORIGIN=ws-\\ task\n", Some("ws- task")),
            ("AC_PERF_ORIGIN=ws-task\\ \n", Some("ws-task ")),
            ("AC_PERF_ORIGIN=\"ws-\\q\"\n", Some("ws-\\q")),
            (
                "AC_PERF_ORIGIN=ws-task #not-a-comment\n",
                Some("ws-task #not-a-comment"),
            ),
            (
                "; AC_PERF_ORIGIN=wrong\n# AC_PERF_ORIGIN=wrong\nAC_PERF_ORIGIN=right\n",
                Some("right"),
            ),
            (
                "OTHER='x\nAC_PERF_ORIGIN=wrong\n'\nAC_PERF_ORIGIN=right\n",
                Some("right"),
            ),
            ("AC_PERF_ORIGIN=right\nAC_PERF_ORIGIN=''\n", Some("")),
            (
                "AC_PERF_ORIGIN=right\nAC_PERF_ORIGIN=wrong\n",
                Some("wrong"),
            ),
            ("AC_PERF_ORIGIN='ws-task", Some("ws-task")),
            ("AC_PERF_ORIGIN=\u{a0}ws-task\n", Some("\u{a0}ws-task")),
            (
                "AC_PERF_ORIGIN=$(touch /tmp/never)\n",
                Some("$(touch /tmp/never)"),
            ),
            ("OTHER=ws-task\n", None),
        ];
        for (text, expected) in cases {
            assert_eq!(
                environment_value(text, "AC_PERF_ORIGIN").as_deref(),
                expected,
                "{text:?}"
            );
        }
    }
}
