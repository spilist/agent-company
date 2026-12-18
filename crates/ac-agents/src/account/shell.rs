//! What the person's login shell has that a service environment lacks: a variable's value.
//!
//! A service keeps the PATH it was installed with, while a Node version switch moves a CLI and the
//! person's shell follows. The shell is asked only for the PATH of a signed-in CLI the service
//! cannot find and for a profile's provider key, with a null input and a time limit. A key is
//! never kept here.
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

type Asked = HashMap<(PathBuf, PathBuf), (Instant, Option<String>)>;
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
    let (begin, end) = (format!("{MARK}-begin\n"), format!("\n{MARK}-end"));
    let start = output.rfind(&begin)? + begin.len();
    let length = output[start..].find(&end)?;
    Some(&output[start..start + length])
}

/// Whether NAME is asked of an interactive shell. Only PATH is, since a version manager sets it
/// in the interactive files, and only without a controlling terminal: an interactive shell takes
/// the terminal's foreground and gives it back only on a clean exit. A provider key is always
/// asked of a plain login shell, so that a service's survey, a selection and a pane read the same
/// files and the board cannot show a start the pane then refuses.
fn interactive(name: &str, terminal: bool) -> bool {
    name == "PATH" && !terminal
}

/// NAME as SHELL's login session under HOME sets it; nothing for an unset or empty one.
pub(super) fn ask(shell: &Path, home: &Path, name: &str, interactive: bool) -> Option<String> {
    let known = shell
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| SHELLS.contains(&n));
    if !known || !shell.is_absolute() || !variable(name) {
        return None;
    }
    let question = format!("printf '%s\\n' {MARK}-begin \"${{{name}-}}\" {MARK}-end");
    let mut command = Command::new(shell);
    command
        .args([if interactive { "-ilc" } else { "-lc" }, &question])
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
    // Only the shell is ended; a job its rc files left in the background is the person's own.
    let _ = child.kill();
    let _ = child.wait();
    between(&String::from_utf8_lossy(&text?))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// AGENT's executable in PATH, the service's or the login shell's alike.
pub(super) fn executable(path: &str, agent: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(agent))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// The shell a start asks: the starter's SHELL, which the binding records for the pane.
pub(super) fn current() -> Option<PathBuf> {
    std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// NAME from SHELL. PATH is remembered for five minutes in this process; a key is asked each
/// time and kept nowhere.
pub(super) fn value(shell: Option<&Path>, home: &Path, name: &str) -> Option<String> {
    let shell = shell?.to_owned();
    let terminal = std::fs::File::open("/dev/tty").is_ok();
    if name != "PATH" {
        return ask(&shell, home, name, interactive(name, terminal));
    }
    let key = (shell, home.to_owned());
    let mut asked = ASKED.lock().ok()?;
    let asked = asked.get_or_insert_with(HashMap::new);
    if let Some((at, value)) = asked.get(&key)
        && at.elapsed() < KEPT
    {
        return value.clone();
    }
    let value = ask(&key.0, home, name, interactive(name, terminal));
    asked.insert(key, (Instant::now(), value.clone()));
    value
}

#[test]
fn only_path_without_a_terminal_is_asked_of_an_interactive_shell() {
    let asked = |name, terminal| interactive(name, terminal);
    assert!(asked("PATH", false));
    assert!(
        !asked("PATH", true),
        "a terminal's foreground is never taken"
    );
    for terminal in [false, true] {
        assert!(
            !asked("GATE_KEY", terminal),
            "a key is read where a pane reads it"
        );
    }
    let noisy =
        format!("noise\n{MARK}-begin\nold\n{MARK}-end\n{MARK}-begin\na b\n{MARK}-end\nmore\n");
    assert_eq!(
        between(&noisy),
        Some("a b"),
        "the last pair, whatever an rc printed"
    );
    // An unset variable still closes the answer, so the reader does not wait for the pipe.
    assert_eq!(between(&format!("{MARK}-begin\n\n{MARK}-end\n")), Some(""));
}
