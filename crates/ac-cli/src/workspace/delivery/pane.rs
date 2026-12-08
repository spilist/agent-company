//! Terminal delivery: the receiver is whatever CLI is open in a tmux pane, locally or over SSH.
use super::types::Availability;
use crate::workspace::Result;
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub struct Pane {
    /// A tmux target as the operator wrote it until `pin` replaces it with the pane's own id.
    pub target: String,
    pub socket: Option<String>,
    pub ssh: Option<String>,
    /// The foreground command seen when the pane was enrolled.
    pub command: String,
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

/// Runs a short command to completion, feeding `input`, and fails unless it exits with success.
pub fn run(program: &str, args: &[String], input: &[u8]) -> Result<Vec<u8>> {
    let (status, output, problem) = finish(program, args, input)?;
    if !status.success() {
        return Err(format!(
            "{program} exited with {status}: {}",
            String::from_utf8_lossy(&problem).trim()
        )
        .into());
    }
    Ok(output)
}

/// Runs a short command to its exit status, output and error text. The command, anything it
/// leaves holding its output, and the first mebibyte of each stream share one ten-second limit.
pub fn finish(
    program: &str,
    args: &[String],
    input: &[u8],
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>)> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("{program} could not start: {error}"))?;
    // A command that exits before reading its input still has an exit status worth reporting.
    let _ = child
        .stdin
        .take()
        .ok_or("command input is unavailable")?
        .write_all(input);
    // Both pipes are drained while the command runs, so a large capture cannot stall it.
    let drain = |stream: Option<Box<dyn Read + Send>>| {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(stream) = stream {
                let mut kept = stream.take(1 << 20);
                let _ = kept.read_to_end(&mut bytes);
                let _ = std::io::copy(&mut kept.into_inner(), &mut std::io::sink());
            }
            let _ = sender.send(bytes);
        });
        receiver
    };
    let output = drain(
        child
            .stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let problem = drain(
        child
            .stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    // The whole group ends with the command, so a helper it started cannot outlive the limit.
    let end = |child: &mut std::process::Child| {
        #[cfg(target_os = "linux")]
        if let Some(group) = i32::try_from(child.id())
            .ok()
            .and_then(rustix::process::Pid::from_raw)
        {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        let _ = child.kill();
        let _ = child.wait();
    };
    let late = || format!("{program} did not finish within 10 seconds");
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            end(&mut child);
            return Err(late().into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let wait = |stream: std::sync::mpsc::Receiver<Vec<u8>>| {
        stream
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()
    };
    let (Some(output), Some(problem)) = (wait(output), wait(problem)) else {
        end(&mut child);
        return Err(late().into());
    };
    Ok((status, output, problem))
}

/// Text of one captured line without escape sequences. With `typed_only`, dim placeholder text
/// and the blank reverse-video cursor cell are dropped too, leaving what a person would read as
/// input.
fn text(line: &str, typed_only: bool) -> String {
    let (mut out, mut dim, mut reverse) = (String::new(), false, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if !(typed_only && (dim || reverse && c.is_whitespace())) {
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
        let mut parameters = parameters.split(';');
        while let Some(parameter) = parameters.next() {
            match parameter {
                "" | "0" => (dim, reverse) = (false, false),
                "2" => dim = true,
                "22" => dim = false,
                "7" => reverse = true,
                "27" => reverse = false,
                // A colour's own arguments are not attributes: 5;n or 2;r;g;b follow it.
                "38" | "48" | "58" => {
                    let arguments = if parameters.next() == Some("2") { 3 } else { 1 };
                    parameters.by_ref().take(arguments).for_each(drop);
                }
                _ => (),
            }
        }
    }
    out
}

const PROMPTS: [char; 2] = ['❯', '›'];
const SHELLS: [&str; 8] = ["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "csh"];
const ASKING: [&str; 11] = [
    "(y/n)",
    "[y/n]",
    "press enter to confirm",
    "yes, proceed",
    "allow command",
    "allow this",
    "would you like to",
    "do you want to",
    "enter to select",
    "enter to confirm",
    "esc to cancel",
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
    // The composer sits at the foot of the screen. A prompt glyph further up is a draft long
    // enough to wrap when text follows it, and stale transcript when nothing does; neither is an
    // empty prompt.
    let composer = lines
        .iter()
        .enumerate()
        .rev()
        .find(|(_, line)| prompt(&text(line, false)).is_some())
        .map(|(at, line)| {
            let draft =
                prompt(&text(line, true)).unwrap_or_else(|| text(line, true).trim().to_owned());
            (lines.len() - at <= 6 || !draft.is_empty()).then_some(draft)
        })
        .unwrap_or_default();
    match composer {
        None => (
            Availability::Unavailable,
            "The pane shows no input prompt; no input was typed".into(),
        ),
        Some(draft) if !draft.is_empty() => (
            Availability::Busy,
            format!("The pane's input line {HOLDS_TEXT}; input remains pending"),
        ),
        Some(_) => (
            Availability::Idle,
            "The pane shows an empty input prompt and no work in progress".into(),
        ),
    }
}

const HOLDS_TEXT: &str = "already holds text";

impl Pane {
    fn tmux(&self, args: &[&str], input: &[u8]) -> Result<String> {
        // Without -u a client outside a UTF-8 locale receives the prompt glyphs as underscores.
        let mut command = vec!["tmux".to_owned(), "-u".to_owned()];
        if let Some(socket) = &self.socket {
            command.extend(["-L".to_owned(), socket.clone()]);
        }
        command.extend(args.iter().map(|arg| (*arg).to_owned()));
        let output = match &self.ssh {
            // The remote shell receives one quoted command line; the local side never interprets
            // it. A non-interactive remote shell lacks the package manager paths tmux is often in.
            Some(host) => run(
                "ssh",
                &[
                    "-o".into(),
                    "BatchMode=yes".into(),
                    "-o".into(),
                    "ConnectTimeout=5".into(),
                    "--".into(),
                    host.clone(),
                    format!(
                        "PATH=\"$PATH:/opt/homebrew/bin:/usr/local/bin\" {}",
                        command
                            .iter()
                            .map(|arg| quote(arg))
                            .collect::<Vec<_>>()
                            .join(" ")
                    ),
                ],
                input,
            )?,
            None => run(&command[0], &command[1..], input)?,
        };
        Ok(String::from_utf8_lossy(&output).into_owned())
    }

    /// Resolves the operator's target once to the pane's own id, so later window changes,
    /// renumbering or focus cannot redirect typing, and remembers which program it runs.
    pub fn pin(&mut self) -> Result<()> {
        let found = self.tmux(
            &[
                "display-message",
                "-p",
                "-t",
                &self.target,
                "#{pane_id} #{pane_current_command}",
            ],
            b"",
        )?;
        let (id, command) = found
            .trim()
            .split_once(' ')
            .filter(|(id, command)| id.starts_with('%') && !command.is_empty())
            .ok_or("tmux did not identify one pane for this target")?;
        if SHELLS.contains(&command) {
            return Err(format!(
                "pane {id} runs the shell {command}, not a CLI session; start the CLI first"
            )
            .into());
        }
        (self.target, self.command) = (id.into(), command.into());
        Ok(())
    }

    /// One tmux call returns the pane's identity line and its styled screen. A pane whose
    /// program changed, exited or is being scrolled by a person is reported without a screen.
    fn screen(&self) -> Result<std::result::Result<(String, String), (Availability, String)>> {
        let output = self.tmux(
            &[
                "display-message",
                "-p",
                "-t",
                &self.target,
                "#{pane_id} #{pane_pid} #{pane_dead} #{pane_in_mode} #{pane_current_command}",
                ";",
                "capture-pane",
                "-p",
                "-e",
                "-t",
                &self.target,
            ],
            b"",
        )?;
        let (identity, screen) = output.split_once('\n').unwrap_or((&output, ""));
        let fields: Vec<&str> = identity.splitn(5, ' ').collect();
        let [id, pid, dead, mode, command] = fields[..] else {
            return Err("tmux did not describe the pane".into());
        };
        let refuse = |availability, detail: String| Ok(Err((availability, detail)));
        if id != self.target || dead != "0" {
            return refuse(
                Availability::Unavailable,
                "The pane's program has exited; no input was typed".into(),
            );
        }
        if command != self.command {
            return refuse(
                Availability::Unavailable,
                format!(
                    "The pane now runs {command}, not {}; no input was typed",
                    self.command
                ),
            );
        }
        if mode != "0" {
            return refuse(
                Availability::Busy,
                "A person is scrolling the pane; input remains pending".into(),
            );
        }
        Ok(Ok((format!("{id} {pid}"), screen.to_owned())))
    }

    fn read(&self) -> Result<(Availability, String, String)> {
        Ok(match self.screen()? {
            Ok((identity, screen)) => {
                let (availability, detail) = classify(&screen);
                (availability, detail, format!("{identity}\n{screen}"))
            }
            Err((availability, detail)) => (availability, detail, String::new()),
        })
    }

    /// Idle is reported only for a screen that stayed the same across two reads: a turn whose
    /// progress hint is cut off still redraws its timer.
    pub fn observe(&self) -> (Availability, String) {
        let settled = || -> Result<(Availability, String)> {
            let (availability, detail, first) = self.read()?;
            if availability != Availability::Idle {
                return Ok((availability, detail));
            }
            std::thread::sleep(Duration::from_millis(700));
            let (availability, detail, second) = self.read()?;
            if availability == Availability::Idle && first != second {
                return Ok((
                    Availability::Busy,
                    "The pane's screen is changing; input remains pending".into(),
                ));
            }
            Ok((availability, detail))
        };
        match settled() {
            Ok((availability, detail)) => (
                availability,
                format!("{detail} (pane {}, {})", self.target, self.command),
            ),
            Err(error) => (
                Availability::Unavailable,
                format!("The pane could not be read: {error}"),
            ),
        }
    }

    /// Pastes one line as a bracketed paste and presses Enter separately; a CLI may ignore an
    /// Enter that arrives inside a paste burst. Enter is pressed only once the text is seen on the
    /// input line, and acceptance is reported only once it has left. Typing is not idempotent, so
    /// every failure names the step reached and is never retried.
    pub fn submit(&self, id: &str, text: &str) -> Result<String> {
        let step = |reached: &'static str| {
            move |error: Box<dyn std::error::Error>| format!("{reached}: {error}")
        };
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let buffer = format!("ac-{id}");
        let (availability, detail, _) = self.read().map_err(step("Nothing was typed"))?;
        if availability != Availability::Idle {
            return Err(format!("Nothing was typed: {detail}").into());
        }
        self.tmux(&["load-buffer", "-b", &buffer, "-"], line.as_bytes())
            .map_err(step("Nothing was typed"))?;
        let paste = [
            "paste-buffer",
            "-p",
            "-d",
            "-b",
            &buffer,
            "-t",
            &self.target,
        ];
        self.tmux(&paste, b"").map_err(step(
            "The paste may or may not have arrived and Enter was not pressed",
        ))?;
        std::thread::sleep(Duration::from_millis(500));
        let unsent = "The text was pasted and Enter was not pressed";
        let (_, detail, _) = self.read().map_err(step(unsent))?;
        if !detail.contains(HOLDS_TEXT) {
            return Err(
                format!("{unsent}, because the input line does not show it: {detail}").into(),
            );
        }
        self.tmux(&["send-keys", "-t", &self.target, "Enter"], b"")
            .map_err(step(
                "The text was pasted and Enter may or may not have arrived",
            ))?;
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(500));
            let (availability, detail, screen) = self
                .read()
                .map_err(step("Enter was pressed and the result could not be read"))?;
            if !detail.contains(HOLDS_TEXT) {
                let identity = screen.lines().next().unwrap_or(&self.target);
                return Ok(format!("tmux {identity} then {availability:?}"));
            }
        }
        Err("Enter was pressed and the text is still on the input line five seconds later".into())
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
        // Colour arguments are not attributes, so a coloured draft is still a draft.
        for coloured in [
            "\u{1b}[38;2;177;185;249m/clear\u{1b}[39m",
            "\u{1b}[38;5;7mdraft\u{1b}[39m",
            "\u{1b}[7mx\u{1b}[27m",
        ] {
            assert_eq!(classify(&claude(coloured, "")).0, Availability::Busy);
        }
        // Codex wraps a long pasted line far above its footer; it is still a draft.
        let wrapped = format!(
            "› Agent Company delivery x\n{}  GPT\n",
            "  more\n".repeat(20)
        );
        assert!(classify(&wrapped).1.contains(HOLDS_TEXT));
        let stale = format!("❯\n{}", "transcript line\n".repeat(7));
        assert_eq!(classify(&stale).0, Availability::Unavailable);
        let confirm = format!("Enter to confirm · Esc to cancel\n{}", claude("", ""));
        assert_eq!(classify(&confirm).0, Availability::Question);
        assert_eq!(classify("").0, Availability::Unavailable);
    }
}
