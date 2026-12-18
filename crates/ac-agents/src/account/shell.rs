//! What the person's login shell has that a service environment lacks: a variable's value.
//!
//! A service keeps the PATH it was installed with, while a Node version switch moves a CLI and the
//! person's shell follows. The shell is asked only for a signed-in CLI the service cannot find or
//! a provider key it lacks, with a null input, a time limit and nothing kept but the answer.
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(10);
const KEPT: Duration = Duration::from_secs(300);
/// Shells that read `-lc` and expand `${NAME-}` alike.
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];
const MARK: &str = "ac-shell-value";

type Asked = HashMap<(PathBuf, PathBuf, String), (Instant, Option<String>)>;
static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

/// Whether NAME can be a shell variable, so it is safe inside the question.
pub(super) fn variable(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && name.len() <= 128
}

/// The text between the last pair of markers for answer INDEX; rc files may print around it.
fn between(output: &str, index: usize) -> Option<&str> {
    let (begin, end) = (
        format!("{MARK}-{index}-begin\n"),
        format!("\n{MARK}-{index}-end"),
    );
    let start = output.rfind(&begin)? + begin.len();
    let length = output[start..].find(&end)?;
    Some(&output[start..start + length])
}

/// How SHELL is asked. An interactive shell reads the rc files where a version manager and
/// exported keys usually live, and it also takes the terminal's foreground, which it gives back
/// only on a clean exit. So with a controlling terminal, as in a worker's pane or a person's
/// own start, the shell is asked as a login shell only, and never as an interactive one.
fn mode(terminal: bool) -> &'static str {
    if terminal { "-lc" } else { "-ilc" }
}

/// Each of NAMES as SHELL's login session under HOME sets it; nothing for an unset or empty one.
pub(super) fn ask(
    shell: &Path,
    home: &Path,
    names: &[&str],
    terminal: bool,
) -> Vec<Option<String>> {
    let known = shell
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| SHELLS.contains(&n));
    let nothing = || names.iter().map(|_| None).collect();
    let asks = !names.is_empty() && names.iter().all(|name| variable(name));
    if !known || !shell.is_absolute() || !asks {
        return nothing();
    }
    let question: String = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            format!("printf '%s\\n' {MARK}-{i}-begin \"${{{name}-}}\" {MARK}-{i}-end;")
        })
        .collect();
    let mut command = Command::new(shell);
    command
        .args([mode(terminal), &question])
        .env_clear()
        .env("HOME", home)
        .env("SHELL", shell)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for kept in ["USER", "LOGNAME"] {
        if let Some(value) = std::env::var_os(kept) {
            command.env(kept, value);
        }
    }
    let Ok(mut child) = command.spawn() else {
        return nothing();
    };
    let Some(mut output) = child.stdout.take() else {
        return nothing();
    };
    let last = names.len() - 1;
    let (send, receive) = mpsc::channel();
    // A background job of an rc file can hold the pipe open, so stop at the last closing marker.
    std::thread::spawn(move || {
        let (mut text, mut chunk) = (Vec::new(), [0; 4096]);
        while text.len() < 1 << 20 {
            match output.read(&mut chunk) {
                Ok(read) if read > 0 => text.extend_from_slice(&chunk[..read]),
                _ => break,
            }
            if between(&String::from_utf8_lossy(&text), last).is_some() {
                break;
            }
        }
        let _ = send.send(text);
    });
    let text = receive.recv_timeout(LIMIT).unwrap_or_default();
    let _ = child.kill();
    let _ = child.wait();
    let text = String::from_utf8_lossy(&text);
    (0..names.len())
        .map(|i| {
            between(&text, i)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

/// NAME from the caller's SHELL, remembered for five minutes in this process. One question also
/// asks for PATH, since a CLI the service lost and its profile's key are wanted together.
pub(super) fn value(home: &Path, name: &str) -> Option<String> {
    let shell = PathBuf::from(std::env::var_os("SHELL").filter(|s| !s.is_empty())?);
    let key = |name: &str| (shell.clone(), home.to_owned(), name.to_owned());
    let mut asked = ASKED.lock().ok()?;
    let asked = asked.get_or_insert_with(HashMap::new);
    if let Some((at, value)) = asked.get(&key(name))
        && at.elapsed() < KEPT
    {
        return value.clone();
    }
    let names = if name == "PATH" {
        vec!["PATH"]
    } else {
        vec![name, "PATH"]
    };
    let terminal = std::fs::File::open("/dev/tty").is_ok();
    let answers = ask(&shell, home, &names, terminal);
    for (name, value) in names.iter().zip(&answers) {
        asked.insert(key(name), (Instant::now(), value.clone()));
    }
    answers.into_iter().next().flatten()
}

#[test]
fn a_shell_is_interactive_only_without_a_terminal_to_take() {
    assert_eq!((mode(false), mode(true)), ("-ilc", "-lc"));
    let two = format!(
        "noise\n{MARK}-0-begin\nold\n{MARK}-0-end\n{MARK}-0-begin\na b\n{MARK}-0-end\n{MARK}-1-begin\n\n{MARK}-1-end\n"
    );
    assert_eq!(
        between(&two, 0),
        Some("a b"),
        "the last pair, whatever an rc printed"
    );
    assert_eq!(between(&two, 1), Some(""));
    assert_eq!(between(&two, 2), None);
}
