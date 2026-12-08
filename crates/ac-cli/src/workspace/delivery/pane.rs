//! Terminal delivery: the receiver is whatever CLI is open in a tmux pane, locally or over SSH.
use super::types::Availability;
use crate::workspace::Result;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub struct Pane {
    pub target: String,
    pub socket: Option<String>,
    pub ssh: Option<String>,
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

/// Runs a short command to completion, feeding `input`, and fails after ten seconds.
pub fn run(program: &str, args: &[String], input: &[u8]) -> Result<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{program} could not start: {error}"))?;
    child
        .stdin
        .take()
        .ok_or("command input is unavailable")?
        .write_all(input)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Err(format!("{program} did not finish within 10 seconds").into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let read = |stream: Option<&mut dyn Read>| -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        stream
            .ok_or("command output is unavailable")?
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let output = read(child.stdout.as_mut().map(|s| s as &mut dyn Read))?;
    if !status.success() {
        let problem = read(child.stderr.as_mut().map(|s| s as &mut dyn Read))?;
        return Err(format!(
            "{program} exited with {status}: {}",
            String::from_utf8_lossy(&problem).trim()
        )
        .into());
    }
    Ok(output)
}

/// Text of one captured line without escape sequences. With `typed_only`, dim placeholder text
/// and the reverse-video cursor cell are dropped too, leaving what a person would read as input.
fn text(line: &str, typed_only: bool) -> String {
    let (mut out, mut dim, mut reverse) = (String::new(), false, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if !(typed_only && (dim || reverse)) {
                out.push(c);
            }
            continue;
        }
        if chars.next_if_eq(&'[').is_none() {
            continue;
        }
        let mut sequence = String::new();
        for c in chars.by_ref() {
            if c.is_ascii_alphabetic() {
                sequence.push(c);
                break;
            }
            sequence.push(c);
        }
        let Some(parameters) = sequence.strip_suffix('m') else {
            continue;
        };
        for parameter in parameters.split(';') {
            match parameter {
                "" | "0" => (dim, reverse) = (false, false),
                "2" => dim = true,
                "22" => dim = false,
                "7" => reverse = true,
                "27" => reverse = false,
                _ => (),
            }
        }
    }
    out
}

const PROMPTS: [char; 2] = ['❯', '›'];
const ASKING: [&str; 9] = [
    "(y/n)",
    "[y/n]",
    "press enter to confirm",
    "yes, proceed",
    "allow command",
    "allow this",
    "would you like to",
    "do you want to",
    "enter to select",
];

/// Reads a styled screen capture. Only an empty composer below a screen that shows neither work
/// in progress nor a question is idle; anything unrecognized is not.
pub fn classify(screen: &str) -> (Availability, String) {
    // Status hints and a busy composer are drawn dim, so markers are read from the full text.
    let lines: Vec<&str> = screen
        .lines()
        .filter(|line| !text(line, false).trim().is_empty())
        .collect();
    let tail = &lines[lines.len().saturating_sub(16)..];
    let lower = tail
        .iter()
        .map(|line| text(line, false).to_lowercase())
        .collect::<Vec<_>>()
        .join("\n");
    if let Some(asking) = ASKING.iter().find(|pattern| lower.contains(**pattern)) {
        return (
            Availability::Question,
            format!("The pane shows a question (\"{asking}\"); input remains pending"),
        );
    }
    if lower.contains("esc to interrupt") || lower.contains("esc interrupt") {
        return (
            Availability::Busy,
            "The pane shows work in progress; input remains pending".into(),
        );
    }
    let prompt = |line: &str| {
        let line = line.trim_start();
        let rest = line.strip_prefix(PROMPTS)?;
        (rest.is_empty() || rest.starts_with([' ', '\u{a0}'])).then(|| rest.trim().to_owned())
    };
    let composer = tail
        .iter()
        .rev()
        .find(|line| prompt(&text(line, false)).is_some())
        .map(|line| {
            prompt(&text(line, true)).unwrap_or_else(|| text(line, true).trim().to_owned())
        });
    match composer {
        None => (
            Availability::Unavailable,
            "The pane shows no input prompt; no input was typed".into(),
        ),
        Some(draft) if !draft.is_empty() => (
            Availability::Busy,
            "The pane's input line already holds text; input remains pending".into(),
        ),
        Some(_) => (
            Availability::Idle,
            "The pane shows an empty input prompt and no work in progress".into(),
        ),
    }
}

impl Pane {
    fn tmux(&self, args: &[&str], input: &[u8]) -> Result<String> {
        let mut command = vec!["tmux".to_owned()];
        if let Some(socket) = &self.socket {
            command.extend(["-L".to_owned(), socket.clone()]);
        }
        command.extend(args.iter().map(|arg| (*arg).to_owned()));
        let output = match &self.ssh {
            // The remote shell receives one quoted command line; the local side never interprets it.
            Some(host) => run(
                "ssh",
                &[
                    "-o".into(),
                    "BatchMode=yes".into(),
                    "-o".into(),
                    "ConnectTimeout=5".into(),
                    "--".into(),
                    host.clone(),
                    command
                        .iter()
                        .map(|arg| quote(arg))
                        .collect::<Vec<_>>()
                        .join(" "),
                ],
                input,
            )?,
            None => run(&command[0], &command[1..], input)?,
        };
        Ok(String::from_utf8_lossy(&output).into_owned())
    }

    fn screen(&self) -> Result<(String, String)> {
        let identity = self.tmux(
            &[
                "display-message",
                "-p",
                "-t",
                &self.target,
                "#{pane_id} #{pane_pid} #{pane_dead}",
            ],
            b"",
        )?;
        let identity = identity.trim();
        if identity.ends_with(" 1") || identity.is_empty() {
            return Err("the pane's program has exited".into());
        }
        let screen = self.tmux(&["capture-pane", "-p", "-e", "-t", &self.target], b"")?;
        Ok((identity.trim_end_matches(" 0").to_owned(), screen))
    }

    pub fn observe(&self) -> (Availability, String) {
        match self.screen() {
            Ok((identity, screen)) => {
                let (availability, detail) = classify(&screen);
                (
                    availability,
                    format!("{detail} (pane and process {identity})"),
                )
            }
            Err(error) => (
                Availability::Unavailable,
                format!("The pane could not be read: {error}"),
            ),
        }
    }

    /// Pastes one line as a bracketed paste and presses Enter separately; a CLI may ignore an
    /// Enter that arrives inside a paste burst. Returns the terminal identity once the text has
    /// left the input line. Typing is not idempotent, so any failure here is uncertain.
    pub fn submit(&self, id: &str, text: &str) -> Result<String> {
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let buffer = format!("ac-{id}");
        self.tmux(&["load-buffer", "-b", &buffer, "-"], line.as_bytes())?;
        self.tmux(
            &[
                "paste-buffer",
                "-p",
                "-d",
                "-b",
                &buffer,
                "-t",
                &self.target,
            ],
            b"",
        )?;
        std::thread::sleep(Duration::from_millis(500));
        self.tmux(&["send-keys", "-t", &self.target, "Enter"], b"")?;
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(500));
            let (identity, screen) = self.screen()?;
            let (availability, detail) = classify(&screen);
            if !detail.contains("already holds text") {
                return Ok(format!("tmux {identity} then {availability:?}"));
            }
        }
        Err("the typed text is still on the input line five seconds after Enter".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_captured_from_real_terminals_are_classified() {
        // Composer lines as captured with styling from Claude Code 2.1.337 and Codex 0.174.0.
        let claude = |input: &str, footer: &str| {
            format!(
                "earlier output\n\u{1b}[39m❯\u{a0}{input}\u{1b}[7m \u{1b}[0m\u{1b}[39m\u{1b}[49m\n────\n  ⏵⏵ bypass permissions on (shift+tab to cycle){footer}\n"
            )
        };
        let codex = |input: &str| {
            format!(
                "  Worked for 11s\n\u{1b}[1m›\u{1b}[0m\u{1b}[39m\u{1b}[49m {input}\n  GPT · agent-company\n"
            )
        };
        let placeholder = "\u{1b}[2mAsk Codex to do anything\u{1b}[0m\u{1b}[39m\u{1b}[49m";
        assert_eq!(classify(&claude("", " · ← 1 agent")).0, Availability::Idle);
        assert_eq!(classify(&codex(placeholder)).0, Availability::Idle);
        for drafted in [claude("DRAFT-xyz", ""), codex("DRAFT-xyz")] {
            let (availability, detail) = classify(&drafted);
            assert_eq!(availability, Availability::Busy);
            assert!(detail.contains("already holds text"));
        }
        // While a turn runs, Claude Code echoes the prompt above and dims its hints.
        let running = format!(
            "❯ Agent Company delivery x\n{}",
            claude("", "\u{1b}[2m · esc to interrupt · ← 1 agent\u{1b}[0m")
        );
        assert_eq!(classify(&running).0, Availability::Busy);
        let echoed = format!("❯ Agent Company delivery x\n● done\n{}", claude("", ""));
        assert_eq!(classify(&echoed).0, Availability::Idle);
        let working = format!(
            "› earlier prompt\n◦ Working (2s • esc to interrupt)\n{}",
            codex(placeholder)
        );
        assert_eq!(classify(&working).0, Availability::Busy);
        let dialog = "  1. Run without daemon this time\n  2. Restart with these settings (recommended)\n› 3. Cancel\n";
        assert_ne!(classify(dialog).0, Availability::Idle);
        let asking = format!(
            "Do you want to proceed?\n❯ 1. Yes\n  2. No\n{}",
            claude("", "")
        );
        assert_eq!(classify(&asking).0, Availability::Question);
        assert_eq!(classify("$ \nplain shell\n").0, Availability::Unavailable);
        assert_eq!(classify("").0, Availability::Unavailable);
    }
}
