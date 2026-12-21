use super::Result;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::termios::{
    InputModes, LocalModes, OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcsetattr,
};
use std::{
    ffi::OsStr,
    fs::File,
    future::poll_fn,
    io::{self, IsTerminal, Read, Write},
    os::unix::ffi::OsStrExt,
    os::unix::fs::OpenOptionsExt,
    task::Poll,
    time::Duration,
};
use tokio::{
    runtime::Runtime,
    signal::unix::{Signal, SignalKind, signal},
};

pub const CANCELLED: &str = "Input cancelled; nothing changed";
pub const STEP: Duration = Duration::from_millis(50);

struct Terminal {
    tty: File,
    saved: Termios,
}

struct Watch {
    runtime: Runtime,
    signals: [Signal; 5],
    seen: bool,
}

pub struct Prompt {
    terminal: Option<Terminal>,
    watch: Option<Watch>,
}

impl Prompt {
    pub fn start() -> Result<Self> {
        if !io::stdin().is_terminal() {
            return Ok(Self {
                terminal: None,
                watch: None,
            });
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        let guard = runtime.enter();
        let signals = [
            signal(SignalKind::interrupt())?,
            signal(SignalKind::terminate())?,
            signal(SignalKind::hangup())?,
            signal(SignalKind::quit())?,
            signal(SignalKind::from_raw(rustix::process::Signal::TSTP.as_raw()))?,
        ];
        drop(guard);
        let path = rustix::termios::ttyname(io::stdin(), Vec::new())?;
        let tty = File::options()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
            .open(OsStr::from_bytes(path.as_bytes()))?;
        let saved = tcgetattr(&tty)?;
        let mut hidden = saved.clone();
        hidden.input_modes = InputModes::empty();
        hidden.local_modes = LocalModes::ISIG;
        hidden.special_codes[SpecialCodeIndex::VMIN] = 1;
        hidden.special_codes[SpecialCodeIndex::VTIME] = 0;
        let watch = Some(Watch {
            runtime,
            signals,
            seen: false,
        });
        tcsetattr(&tty, OptionalActions::Now, &hidden)?;
        Ok(Self {
            terminal: Some(Terminal { tty, saved }),
            watch,
        })
    }

    pub fn interactive(&self) -> bool {
        self.watch.is_some()
    }

    pub fn cancelled(&mut self, wait: Duration) -> bool {
        let Some(watch) = &mut self.watch else {
            return false;
        };
        if !watch.seen {
            let signals = &mut watch.signals;
            watch.seen = watch.runtime.block_on(async {
                tokio::task::yield_now().await;
                let any = poll_fn(|cx| {
                    if signals.iter_mut().any(|s| s.poll_recv(cx).is_ready()) {
                        Poll::Ready(())
                    } else {
                        Poll::Pending
                    }
                });
                tokio::time::timeout(wait, any).await.is_ok()
            });
        }
        watch.seen
    }

    pub fn read(&mut self, name: &str) -> Result<String> {
        let mut line = String::new();
        if self.terminal.is_some() {
            write!(io::stderr(), "{name}: ")?;
            io::stderr().flush()?;
            let answer = self.answer();
            writeln!(io::stderr())?;
            return answer;
        }
        if io::stdin().read_line(&mut line)? == 0 {
            return Err(format!("No value for {name}; nothing changed").into());
        }
        if !line.ends_with('\n') {
            return Err(CANCELLED.into());
        }
        if line.contains(['\u{3}', '\u{4}', '\0']) {
            return Err(CANCELLED.into());
        }
        Ok(line.trim_end_matches(['\n', '\r']).to_owned())
    }

    fn answer(&mut self) -> Result<String> {
        let step = Timespec::try_from(STEP)?;
        let mut line = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            let tty = &self.terminal.as_ref().ok_or(CANCELLED)?.tty;
            let mut events = [PollFd::new(tty, PollFlags::IN)];
            let status = poll(&mut events, Some(&step));
            if self.cancelled(Duration::ZERO) {
                return Err(CANCELLED.into());
            }
            match status {
                Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                Err(error) => return Err(error.into()),
                Ok(_) => (),
            }
            let count = self
                .terminal
                .as_mut()
                .ok_or(CANCELLED)?
                .tty
                .read(&mut chunk)?;
            if count == 0 {
                return Err(CANCELLED.into());
            }
            for (index, &byte) in chunk[..count].iter().enumerate() {
                match byte {
                    3 | 4 => return Err(CANCELLED.into()),
                    b'\r' | b'\n' => {
                        if index + 1 != count
                            || line.len() > super::LIMIT
                            || line.iter().any(u8::is_ascii_control)
                        {
                            return Err("Expected one value up to 1 MiB without control characters; nothing changed".into());
                        }
                        return String::from_utf8(line).map_err(|_| "Value must be UTF-8".into());
                    }
                    _ if line.len() <= super::LIMIT => line.push(byte),
                    _ => (),
                }
            }
        }
    }

    pub fn restore(&mut self) -> Result<()> {
        if let Some(terminal) = &self.terminal {
            tcsetattr(&terminal.tty, OptionalActions::Flush, &terminal.saved)?;
            self.terminal = None;
        }
        Ok(())
    }
}

impl Drop for Prompt {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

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
