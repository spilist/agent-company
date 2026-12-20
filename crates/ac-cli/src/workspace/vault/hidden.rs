use super::Result;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::termios::{LocalModes, OptionalActions, Termios, tcgetattr, tcsetattr};
use std::{
    ffi::OsStr,
    fs::File,
    future::poll_fn,
    io::{self, IsTerminal, Read, Write},
    os::unix::ffi::OsStrExt,
    os::unix::fs::OpenOptionsExt,
    os::unix::net::UnixStream,
    task::Poll,
};
use tokio::{
    runtime::Runtime,
    signal::unix::{SignalKind, signal},
};

struct Terminal {
    tty: File,
    saved: Termios,
    cancel: UnixStream,
    _runtime: Runtime,
}

pub struct Prompt(Option<Terminal>);

impl Prompt {
    pub fn start() -> Result<Self> {
        if !io::stdin().is_terminal() {
            return Ok(Self(None));
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_io()
            .build()?;
        let guard = runtime.enter();
        let path = rustix::termios::ttyname(io::stdin(), Vec::new())?;
        let tty = File::options()
            .read(true)
            .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
            .open(OsStr::from_bytes(path.as_bytes()))?;
        let (cancel, wake) = UnixStream::pair()?;
        let mut signals = [
            signal(SignalKind::interrupt())?,
            signal(SignalKind::terminate())?,
            signal(SignalKind::hangup())?,
            signal(SignalKind::quit())?,
            signal(SignalKind::from_raw(rustix::process::Signal::TSTP.as_raw()))?,
        ];
        drop(guard);
        runtime.spawn(async move {
            poll_fn(|cx| {
                if signals
                    .iter_mut()
                    .any(|signal| signal.poll_recv(cx).is_ready())
                {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
            drop(wake);
        });
        let saved = tcgetattr(&tty)?;
        let mut hidden = saved.clone();
        hidden
            .local_modes
            .remove(LocalModes::ECHO | LocalModes::ECHONL);
        hidden
            .local_modes
            .insert(LocalModes::ICANON | LocalModes::ISIG);
        tcsetattr(&tty, OptionalActions::Now, &hidden)?;
        Ok(Self(Some(Terminal {
            tty,
            saved,
            cancel,
            _runtime: runtime,
        })))
    }

    pub fn read(&mut self, name: &str) -> Result<String> {
        let mut line = String::new();
        if let Some(Terminal { tty, cancel, .. }) = &mut self.0 {
            write!(io::stderr(), "{name}: ")?;
            io::stderr().flush()?;
            let mut events = [
                PollFd::new(&*cancel, PollFlags::IN),
                PollFd::new(&*tty, PollFlags::IN),
            ];
            let status = poll(&mut events, None);
            writeln!(io::stderr())?;
            if status == Err(rustix::io::Errno::INTR) || !events[0].revents().is_empty() {
                return Err("Input cancelled; nothing changed".into());
            }
            status?;
            let mut input = vec![0u8; super::LIMIT + 1];
            let count = tty.read(&mut input)?;
            if !input[..count].ends_with(b"\n") {
                return Err("Input cancelled; nothing changed".into());
            }
            line.push_str(std::str::from_utf8(&input[..count]).map_err(|_| "Value must be UTF-8")?);
        } else {
            if io::stdin().read_line(&mut line)? == 0 {
                return Err(format!("No value for {name}; nothing changed").into());
            }
            if !line.ends_with('\n') {
                return Err("Input cancelled; nothing changed".into());
            }
        }
        if line.contains(['\u{3}', '\u{4}', '\0']) {
            return Err("Input cancelled; nothing changed".into());
        }
        Ok(line.trim_end_matches(['\n', '\r']).to_owned())
    }

    pub fn restore(&mut self) -> Result<()> {
        if let Some(terminal) = &self.0 {
            tcsetattr(&terminal.tty, OptionalActions::Flush, &terminal.saved)?;
            self.0 = None;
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
