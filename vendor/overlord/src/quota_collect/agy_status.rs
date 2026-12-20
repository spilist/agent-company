use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub(crate) const FORCE_FILE: &str = "AGY_CLI_FORCE_FILE_TOKEN_STORAGE";
pub(super) const OUTPUT_LIMIT: usize = 64 * 1024;

pub(super) enum Status {
    SignedIn(String),
    NotSignedIn,
    Unreadable,
}

pub(super) fn read(executable: &Path, home: &Path, path: &str) -> Status {
    let path = match path {
        "" => "/usr/bin:/bin",
        value => value,
    };
    let child = Command::new(executable)
        .args(["login", "--status"])
        .env_clear()
        .env("HOME", home)
        .env("PATH", path)
        .env(FORCE_FILE, "1")
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return Status::Unreadable;
    };
    collect(&mut child).unwrap_or_else(|| {
        let _ = child.kill();
        let _ = child.wait();
        Status::Unreadable
    })
}

fn read_status(pipe: impl Read + Send + 'static) -> Option<mpsc::Receiver<String>> {
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .spawn(move || {
            let mut text = String::new();
            let mut bounded = pipe.take(OUTPUT_LIMIT as u64 + 1);
            if bounded.read_to_string(&mut text).is_ok() && text.len() <= OUTPUT_LIMIT {
                let _ = send.send(text);
            }
        })
        .ok()?;
    Some(receive)
}

fn collect(child: &mut Child) -> Option<Status> {
    let stdout = read_status(child.stdout.take()?)?;
    let stderr = read_status(child.stderr.take()?)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        match child.try_wait().ok()? {
            Some(status) => break status,
            None if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            None => return None,
        }
    };
    let deadline = Instant::now() + Duration::from_millis(500);
    let read = |pipe: mpsc::Receiver<String>| {
        pipe.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()
    };
    Some(classify(status, &read(stdout)?, &read(stderr)?))
}

fn classify(status: ExitStatus, stdout: &str, stderr: &str) -> Status {
    if status.success() {
        return signed_in(stdout, stderr).map_or(Status::Unreadable, Status::SignedIn);
    }
    let claimed = stdout
        .lines()
        .chain(stderr.lines())
        .any(|line| line.trim_start().starts_with("Signed in as"));
    if status.code() == Some(1) && !claimed {
        Status::NotSignedIn
    } else {
        Status::Unreadable
    }
}

const FAILURES: &[&str] = &[
    "error:",
    "not signed in",
    "signed out",
    "login required",
    "login failed",
];

pub(super) fn signed_in(stdout: &str, stderr: &str) -> Option<String> {
    let mut account = None;
    for stream in [stdout, stderr] {
        for line in stream.lines().map(str::trim) {
            let lower = line.to_ascii_lowercase();
            if FAILURES.iter().any(|message| lower.starts_with(message)) {
                return None;
            }
            let Some(rest) = line.strip_prefix("Signed in as") else {
                continue;
            };
            let rest = rest.strip_prefix(' ')?;
            let email = rest
                .strip_suffix('.')
                .unwrap_or(rest)
                .strip_suffix(" (Google OAuth)")?
                .trim();
            if email.is_empty()
                || email.len() > 320
                || email.chars().any(|c| c.is_whitespace() || c.is_control())
                || account.is_some_and(|seen| seen != email)
            {
                return None;
            }
            account = Some(email);
        }
        account?;
    }
    account.map(str::to_owned)
}
