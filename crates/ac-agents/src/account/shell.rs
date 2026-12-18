//! What the person's login shell has that a service environment lacks: one variable's value.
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
/// Shells that read `-ilc` and expand `${NAME-}` alike.
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];
const BEGIN: &str = "ac-shell-value-begin";
const END: &str = "ac-shell-value-end";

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

/// The text between the last pair of markers; rc files may print before and after it.
fn between(output: &str) -> Option<&str> {
    let start = output.rfind(&format!("{BEGIN}\n"))? + BEGIN.len() + 1;
    let length = output[start..].find(&format!("\n{END}"))?;
    Some(&output[start..start + length]).filter(|value| !value.is_empty())
}

/// NAME as SHELL's interactive login session under HOME sets it.
pub(super) fn ask(shell: &Path, home: &Path, name: &str) -> Option<String> {
    let known = shell
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| SHELLS.contains(&n));
    if !known || !shell.is_absolute() || !variable(name) {
        return None;
    }
    let question = format!("printf '%s\\n' {BEGIN} \"${{{name}-}}\" {END}");
    let mut command = Command::new(shell);
    command
        .args(["-ilc", &question])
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
    let mut child = command.spawn().ok()?;
    let mut output = child.stdout.take()?;
    let (send, receive) = mpsc::channel();
    // A background job of an rc file can hold the pipe open, so stop at the closing marker.
    std::thread::spawn(move || {
        let (mut text, mut chunk) = (Vec::new(), [0; 4096]);
        while text.len() < 1 << 20 {
            match output.read(&mut chunk) {
                Ok(read) if read > 0 => text.extend_from_slice(&chunk[..read]),
                _ => break,
            }
            if between(&String::from_utf8_lossy(&text)).is_some() {
                break;
            }
        }
        let _ = send.send(text);
    });
    let text = receive.recv_timeout(LIMIT).ok();
    let _ = child.kill();
    let _ = child.wait();
    between(&String::from_utf8_lossy(&text?)).map(str::to_owned)
}

/// `ask` with the caller's SHELL, remembered for five minutes in this process.
pub(super) fn value(home: &Path, name: &str) -> Option<String> {
    let shell = PathBuf::from(std::env::var_os("SHELL").filter(|s| !s.is_empty())?);
    let key = (shell, home.to_owned(), name.to_owned());
    let mut asked = ASKED.lock().ok()?;
    let asked = asked.get_or_insert_with(HashMap::new);
    if let Some((at, value)) = asked.get(&key)
        && at.elapsed() < KEPT
    {
        return value.clone();
    }
    let value = ask(&key.0, home, name);
    asked.insert(key, (Instant::now(), value.clone()));
    value
}
