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
const SHELLS_THAT_READ_LC_ALIKE: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];
const MARK: &str = "ac-shell-value";

type Asked = HashMap<(PathBuf, PathBuf), (Instant, Option<String>)>;
static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

pub(super) fn variable(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && name.len() <= 128
}

fn between_last_marks(output: &str) -> Option<&str> {
    let (begin, end) = (format!("{MARK}-begin\n"), format!("\n{MARK}-end"));
    let start = output.rfind(&begin)? + begin.len();
    let length = output[start..].find(&end)?;
    Some(&output[start..start + length])
}

fn interactive_without_terminal(terminal: bool) -> bool {
    !terminal
}

pub(super) fn ask_path(shell: &Path, home: &Path, interactive: bool) -> Option<String> {
    let known = shell
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| SHELLS_THAT_READ_LC_ALIKE.contains(&n));
    if !known || !shell.is_absolute() {
        return None;
    }
    let question = format!("printf '%s\\n' {MARK}-begin \"${{PATH-}}\" {MARK}-end");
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
    std::thread::spawn(move || {
        let (mut text, mut chunk) = (Vec::new(), [0; 4096]);
        while text.len() < 1 << 20 {
            match output.read(&mut chunk) {
                Ok(read) if read > 0 => text.extend_from_slice(&chunk[..read]),
                _ => break,
            }
            if between_last_marks(&String::from_utf8_lossy(&text)).is_some() {
                break;
            }
        }
        let _ = send.send(text);
    });
    let text = receive.recv_timeout(LIMIT).ok();
    let _ = child.kill();
    let _ = child.wait();
    between_last_marks(&String::from_utf8_lossy(&text?))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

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

pub(super) fn login_path(home: &Path) -> Option<String> {
    let shell = PathBuf::from(std::env::var_os("SHELL").filter(|s| !s.is_empty())?);
    let terminal = std::fs::File::open("/dev/tty").is_ok();
    let key = (shell, home.to_owned());
    let mut asked = ASKED.lock().ok()?;
    let asked = asked.get_or_insert_with(HashMap::new);
    if let Some((at, value)) = asked.get(&key)
        && at.elapsed() < KEPT
    {
        return value.clone();
    }
    let value = ask_path(&key.0, home, interactive_without_terminal(terminal));
    asked.insert(key, (Instant::now(), value.clone()));
    value
}

#[test]
fn a_terminal_foreground_is_never_taken_and_the_last_marks_win() {
    assert!(interactive_without_terminal(false));
    assert!(!interactive_without_terminal(true));
    let noisy =
        format!("noise\n{MARK}-begin\nold\n{MARK}-end\n{MARK}-begin\na b\n{MARK}-end\nmore\n");
    assert_eq!(between_last_marks(&noisy), Some("a b"));
    assert_eq!(
        between_last_marks(&format!("{MARK}-begin\n\n{MARK}-end\n")),
        Some(""),
        "an unset variable still closes the answer"
    );
}
