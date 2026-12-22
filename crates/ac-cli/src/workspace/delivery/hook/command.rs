use serde_json::Value;

pub(super) const OVERDUE_REPLY_FORM: &str = "While a commander message is overdue, only one plain `ac workspace reply|resolve|ask|show ...` command runs. Quote the text in single quotes, which keep every character including ; ( ) $ \" and newlines (write a single quote as '\\''), or in double quotes without an unescaped $ or backtick. Do not add a second command, pipe, redirection or substitution, for example: ac workspace reply THREAD 'Done; checked (twice).'";

pub(super) fn literal_words_of_one_simple_command(command: &str) -> Option<Vec<String>> {
    if command.contains('\0') {
        return None;
    }
    let (mut words, mut word, mut chars) = (Vec::new(), None::<String>, command.chars());
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => words.extend(word.take()),
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '$' | '`' => return None,
                        '\\' => match chars.next()? {
                            '\n' => return None,
                            c @ ('$' | '`' | '"' | '\\') => word.push(c),
                            c => word.extend(['\\', c]),
                        },
                        c => word.push(c),
                    }
                }
            }
            '\\' => match chars.next()? {
                '\n' | '\r' => return None,
                c => word.get_or_insert_default().push(c),
            },
            '=' if word.is_none() => return None,
            c if !c.is_ascii() || c.is_ascii_alphanumeric() || "-_./:@+,=".contains(c) => {
                word.get_or_insert_default().push(c);
            }
            _ => return None,
        }
    }
    words.extend(word);
    Some(words)
}

pub(super) fn safe_command(event: &Value) -> bool {
    if event["tool_name"].as_str() != Some("Bash") {
        return false;
    }
    let Some(command) = event["tool_input"]["command"].as_str() else {
        return false;
    };
    literal_words_of_one_simple_command(command).is_some_and(|words| {
        let mut words = words.iter().map(String::as_str);
        matches!(
            (words.next(), words.next(), words.next()),
            (
                Some("ac"),
                Some("workspace"),
                Some("reply" | "ask" | "resolve" | "show")
            )
        )
    })
}
