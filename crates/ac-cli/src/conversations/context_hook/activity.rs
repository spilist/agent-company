use super::{Connection, Env, Hook, Result, params};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

const LANGUAGES: [(&str, &str); 12] = [
    ("py", "Python"),
    ("js", "JavaScript"),
    ("mjs", "JavaScript"),
    ("cjs", "JavaScript"),
    ("ts", "TypeScript"),
    ("rb", "Ruby"),
    ("php", "PHP"),
    ("pl", "Perl"),
    ("sh", "Shell"),
    ("rs", "Rust"),
    ("go", "Go"),
    ("java", "Java"),
];

#[derive(Debug, PartialEq, Eq)]
struct Action {
    kind: &'static str,
    executable: Option<String>,
    path: PathBuf,
    language: Option<&'static str>,
}

fn language(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    LANGUAGES
        .iter()
        .find_map(|(name, language)| (*name == extension).then_some(*language))
}

fn hash(text: &str) -> String {
    let mut value = 0xcbf29ce484222325u64;
    for byte in text.bytes() {
        value ^= u64::from(byte);
        value = value.wrapping_mul(0x100000001b3);
    }
    format!("{value:016x}")
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => out.push(component.as_os_str()),
        }
    }
    out
}

fn path_from(base: &Path, text: &str) -> Option<PathBuf> {
    let text = text.trim_matches(['\'', '"']);
    if text.is_empty()
        || text.starts_with('-')
        || text.contains('=')
        || text.contains("://")
        || text.starts_with('$')
        || text.contains(['*', '?', ';', '|', '&', '<', '>', '$', '`'])
    {
        return None;
    }
    let path = Path::new(text);
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    let path = normalize(&path);
    (language(&path).is_some() || text.contains('/')).then_some(path)
}

fn commands(text: &str, base: &Path, out: &mut Vec<Action>) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let Some(program) = words.iter().find(|word| !word.contains('=')) else {
        return;
    };
    let program = Path::new(program.trim_matches(['\'', '"']))
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("shell");
    let shell = matches!(
        program,
        "sh" | "bash" | "zsh" | "cmd" | "powershell" | "pwsh"
    );
    let interpreter = matches!(
        program,
        "python" | "python3" | "node" | "ruby" | "php" | "perl" | "deno" | "bun"
    );
    if shell {
        for word in words.iter().skip(1) {
            if !word.starts_with('-') && word.contains(' ') {
                commands(word.trim_matches(['\'', '"']), base, out);
            }
        }
    }
    for word in words.iter().skip(1) {
        let Some(path) = path_from(base, word) else {
            continue;
        };
        let language = language(&path);
        if interpreter || language.is_some() {
            out.push(Action {
                kind: "command",
                executable: Some(program.into()),
                path,
                language,
            });
        }
    }
    if interpreter
        && !out
            .iter()
            .any(|action| action.executable.as_deref() == Some(program))
    {
        out.push(Action {
            kind: "command",
            executable: Some(program.into()),
            path: base.to_path_buf(),
            language: None,
        });
    }
}

fn patches(text: &str, base: &Path, out: &mut Vec<Action>) {
    for line in text.lines() {
        let path = ["*** Add File: ", "*** Update File: ", "*** Delete File: "]
            .iter()
            .find_map(|prefix| line.strip_prefix(prefix));
        if let Some(path) = path {
            let path = normalize(&base.join(path.trim()));
            out.push(Action {
                kind: "file",
                executable: None,
                language: language(&path),
                path,
            });
        }
    }
}

fn collect<'a>(value: &'a Value, key: Option<&'a str>, out: &mut Vec<(&'a str, &'a Value)>) {
    match value {
        Value::Object(map) => {
            for (name, child) in map {
                collect(child, Some(name), out);
            }
        }
        Value::Array(_) if matches!(key, Some("command" | "cmd")) => {
            if let Some(key) = key {
                out.push((key, value));
            }
        }
        Value::Array(items) => {
            for child in items {
                collect(child, key, out);
            }
        }
        _ => {
            if let Some(key) = key {
                out.push((key, value));
            }
        }
    }
}

fn actions(event: &Value, checkout: &Path) -> Vec<Action> {
    let mut values = Vec::new();
    collect(
        event.get("tool_input").unwrap_or(&Value::Null),
        None,
        &mut values,
    );
    if values.is_empty() {
        collect(
            event.get("input").unwrap_or(&Value::Null),
            None,
            &mut values,
        );
    }
    let cwd = values
        .iter()
        .find_map(|(key, value)| {
            matches!(*key, "cwd" | "workdir")
                .then(|| value.as_str())
                .flatten()
        })
        .map(PathBuf::from)
        .unwrap_or_else(|| checkout.to_path_buf());
    let mut out = Vec::new();
    for (key, value) in values {
        match (key, value) {
            ("command" | "cmd", Value::String(text)) => {
                patches(text, &cwd, &mut out);
                commands(text, &cwd, &mut out);
            }
            ("command" | "cmd", Value::Array(words)) => {
                let shell = words
                    .first()
                    .and_then(Value::as_str)
                    .is_some_and(|program| {
                        matches!(
                            Path::new(program)
                                .file_name()
                                .and_then(|name| name.to_str()),
                            Some("sh" | "bash" | "zsh")
                        )
                    });
                if shell && words.len() >= 3 && words[2].is_string() {
                    let text = words[2].as_str().unwrap_or_default();
                    patches(text, &cwd, &mut out);
                    commands(text, &cwd, &mut out);
                    continue;
                }
                let mut text = String::new();
                for word in words {
                    if let Some(word) = word.as_str() {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        text.push_str(word);
                    }
                }
                patches(&text, &cwd, &mut out);
                commands(&text, &cwd, &mut out);
            }
            ("path" | "file_path" | "notebook_path", Value::String(path)) => {
                if let Some(path) = path_from(&cwd, path) {
                    out.push(Action {
                        kind: "file",
                        executable: None,
                        language: language(&path),
                        path,
                    });
                }
            }
            _ => {}
        }
    }
    out.sort_by(|a, b| (a.kind, &a.executable, &a.path).cmp(&(b.kind, &b.executable, &b.path)));
    out.dedup();
    out.truncate(16);
    out
}

pub(super) fn capture(
    db: &Connection,
    env: &Env,
    provider: &str,
    hook: &Hook,
    event: &Value,
) -> Result<()> {
    if hook.session.is_empty() {
        return Ok(());
    }
    let checkout = PathBuf::from(env.checkout);
    let actions = actions(event, &checkout);
    let mut seen = BTreeSet::new();
    let tool = event["tool_name"]
        .as_str()
        .or_else(|| event["tool"].as_str())
        .unwrap_or("tool");
    for action in actions {
        let inside = action.path.strip_prefix(&checkout).ok();
        let subject = inside
            .map(|path| path.to_string_lossy().into_owned())
            .or_else(|| {
                action
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        if subject.is_empty() || subject.len() > 240 {
            continue;
        }
        let fingerprint = hash(&format!(
            "{}:{}:{}:{}",
            tool,
            action.kind,
            action.executable.as_deref().unwrap_or_default(),
            action.path.to_string_lossy()
        ));
        let event_hash = hash(&format!("{}:{}:{}", hook.turn, tool, fingerprint));
        if !seen.insert(event_hash.clone()) {
            continue;
        }
        db.execute(
            "INSERT OR IGNORE INTO activity_event(session,provider,checkout,at,tool,kind,executable,language,subject,inside,fingerprint,event_hash)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                hook.session,
                provider,
                env.checkout,
                env.now,
                tool,
                action.kind,
                action.executable,
                action.language,
                subject,
                inside.is_some() as i64,
                fingerprint,
                event_hash
            ],
        )?;
    }
    Ok(())
}

pub(super) fn prepare(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS activity_event (
           id INTEGER PRIMARY KEY,
           session TEXT NOT NULL,
           provider TEXT NOT NULL,
           checkout TEXT NOT NULL,
           at INTEGER NOT NULL,
           tool TEXT NOT NULL,
           kind TEXT NOT NULL,
           executable TEXT,
           language TEXT,
           subject TEXT,
           inside INTEGER,
           fingerprint TEXT NOT NULL,
           event_hash TEXT NOT NULL,
           UNIQUE(session, event_hash)
         );
         CREATE INDEX IF NOT EXISTS activity_event_at ON activity_event(id);
         CREATE INDEX IF NOT EXISTS activity_event_checkout ON activity_event(checkout, id);",
    )?;
    Ok(())
}

pub(super) fn ask(name: &str, env: &Env, hook: &Hook, event: &Value) -> Result<String> {
    if hook.moment == super::Moment::PreTool
        && let Err(error) =
            super::open_store(env.state).and_then(|db| capture(&db, env, name, hook, event))
    {
        eprintln!("ac activity capture: {error}");
    }
    Ok(crate::workspace::ask_hook(super::agent(name)?, hook, event))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn python_outside_checkout_keeps_only_path_and_program_facts() {
        let checkout = Path::new("/repo");
        let event = json!({"tool_name":"exec_command","tool_input":{"cmd":["bash","-lc","OPENAI_API_KEY=secret python3 /state/mk.py --token secret"]}});
        let found = actions(&event, checkout);
        assert!(found.iter().any(|action| {
            action.executable.as_deref() == Some("python3")
                && action.path == Path::new("/state/mk.py")
                && action.language == Some("Python")
        }));
        let stored = format!("{found:?}");
        assert!(!stored.contains("secret"));
    }

    #[test]
    fn patches_name_files_without_retaining_contents() {
        let checkout = Path::new("/repo");
        let event = json!({"tool_name":"apply_patch","tool_input":{"cmd":"*** Begin Patch\n*** Add File: src/tool.py\n+secret contents\n*** End Patch"}});
        let found = actions(&event, checkout);
        assert!(
            found
                .iter()
                .any(|action| action.path == Path::new("/repo/src/tool.py"))
        );
        assert!(!format!("{found:?}").contains("secret contents"));
    }

    #[test]
    fn direct_argv_execution_records_python_script_through_local_hook() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let pushed = json!({
            "hook_event_name": "PreToolUse",
            "session_id": "smells-argv-test",
            "turn_id": "t",
            "tool_name": "exec_command",
            "tool_input": {"cmd": ["python3", "/state/example.py"]}
        });
        let hook = ac_agents::hook(&pushed).unwrap().unwrap();
        let env = Env {
            state: &state,
            vars: Default::default(),
            checkout: "/repo",
            now: 7_200,
        };
        super::super::handle_event(&hook, "codex", &env, &pushed).unwrap();
        let db = Connection::open(state.join("codex-inputs.sqlite3")).unwrap();
        let found: (String, Option<String>, Option<String>, Option<String>, i64) = db
            .query_row(
                "SELECT kind, executable, language, subject, inside FROM activity_event WHERE session=?1",
                ["smells-argv-test"],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            found,
            (
                "command".into(),
                Some("python3".into()),
                Some("Python".into()),
                Some("example.py".into()),
                0,
            )
        );
    }

    #[test]
    fn alternate_provider_file_and_shell_inputs_are_normalized_without_commands() {
        let checkout = Path::new("/repo");
        let event = json!({"tool_name":"Bash","tool_input":{"command":"python3 /state/tool.py --password hidden"}});
        let found = actions(&event, checkout);
        assert!(found.iter().any(|action| {
            action.executable.as_deref() == Some("python3")
                && action.path == Path::new("/state/tool.py")
        }));
        let write = json!({"tool_name":"Write","tool_input":{"file_path":"/repo/src/new.ts","content":"secret"}});
        let found = actions(&write, checkout);
        assert!(found.iter().any(|action| {
            action.path == Path::new("/repo/src/new.ts") && action.language == Some("TypeScript")
        }));
        assert!(!format!("{found:?}").contains("secret"));
    }
}
