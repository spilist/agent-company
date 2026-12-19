//! Shell-independent hidden input for `ac vault set`.
use super::Result;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, IsTerminal, Write},
    process::{Command, Stdio},
};

pub struct Prompt {
    saved: Option<String>,
    input: BufReader<Box<dyn io::Read>>,
}

impl Prompt {
    pub fn start() -> Result<Self> {
        if !io::stdin().is_terminal() {
            return Ok(Self {
                saved: None,
                input: BufReader::new(Box::new(io::stdin())),
            });
        }
        let tty = || File::open("/dev/tty");
        let saved = Command::new("stty")
            .arg("-g")
            .stdin(tty()?)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .ok_or(
                "Cannot read terminal settings with stty; redirect one value per line instead",
            )?;
        // Without isig, Ctrl-C reaches us as a byte, so the echo is always restored.
        let status = Command::new("stty")
            .args(["-echo", "-isig"])
            .stdin(tty()?)
            .status()?;
        let restore = |saved: &str| {
            let _ = Command::new("stty")
                .arg(saved)
                .stdin(tty().unwrap())
                .status();
        };
        if !status.success() {
            restore(&saved);
            return Err("Cannot turn off terminal echo".into());
        }
        match tty() {
            Ok(file) => Ok(Self {
                saved: Some(saved),
                input: BufReader::new(Box::new(file)),
            }),
            Err(e) => {
                restore(&saved);
                Err(e.into())
            }
        }
    }

    pub fn read(&mut self, name: &str) -> Result<String> {
        if self.saved.is_some() {
            write!(io::stderr(), "{name}: ")?;
            io::stderr().flush()?;
        }
        let mut line = String::new();
        let mut bytes = Vec::new();
        if self.input.read_until(b'\n', &mut bytes)? == 0 {
            return Err(format!("No value for {name}; nothing changed").into());
        }
        line.push_str(std::str::from_utf8(&bytes).map_err(|_| "Value must be UTF-8")?);
        if self.saved.is_some() {
            writeln!(io::stderr())?;
        }
        if line.contains(['\u{3}', '\u{4}', '\0']) {
            return Err("Input cancelled; nothing changed".into());
        }
        Ok(line.trim_end_matches(['\n', '\r']).to_owned())
    }
}

impl Drop for Prompt {
    fn drop(&mut self) {
        if let (Some(saved), Ok(tty)) = (&self.saved, File::open("/dev/tty")) {
            let _ = Command::new("stty")
                .arg(saved)
                .stdin(tty)
                .stdout(Stdio::null())
                .status();
        }
    }
}

/// Quote a value so `decode` and `settings` read it back unchanged.
pub fn encode(value: &str) -> String {
    let plain = |c: char| !c.is_whitespace() && !"'\"`\\$#".contains(c);
    if value.chars().all(plain) {
        return value.to_owned();
    }
    if !value.contains(['\'', '\\', '\n', '\r']) {
        return format!("'{value}'");
    }
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
