use super::{matches, vault};
use rustix::{
    event::{PollFd, PollFlags, poll},
    process::{Pid, Signal, kill_process},
    pty::{OpenptFlags, grantpt, ioctl_tiocgptpeer, openpt, unlockpt},
    termios::{LocalModes, tcgetattr},
};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    process::{Child, Command},
    time::{Duration, Instant},
};

pub(super) struct Terminal {
    pub master: Option<File>,
    pub slave: File,
    output: Vec<u8>,
}

impl Terminal {
    pub fn open() -> Self {
        let flags = OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC;
        let master = File::from(openpt(flags).unwrap());
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let slave = File::from(ioctl_tiocgptpeer(&master, flags).unwrap());
        Self {
            master: Some(master),
            slave,
            output: Vec::new(),
        }
    }

    pub fn modes(&self) -> LocalModes {
        tcgetattr(&self.slave).unwrap().local_modes
    }

    pub fn write(&self, bytes: &[u8]) {
        self.master.as_ref().unwrap().write_all(bytes).unwrap();
    }

    pub fn set(&self, home: &Path, names: &[&str]) -> Child {
        Command::new("setsid")
            .args(["--ctty", env!("CARGO_BIN_EXE_ac"), "vault", "set"])
            .args(["fixture", "live"])
            .args(names)
            .env("HOME", home)
            .stdin(self.slave.try_clone().unwrap())
            .stdout(self.slave.try_clone().unwrap())
            .stderr(self.slave.try_clone().unwrap())
            .spawn()
            .unwrap()
    }

    fn read(&mut self, within: Duration, until: impl Fn(&[u8]) -> bool) {
        let master = self.master.as_mut().unwrap();
        let end = Instant::now() + within;
        while !until(&self.output) && Instant::now() < end {
            let timeout = Duration::from_millis(50).try_into().unwrap();
            if poll(&mut [PollFd::new(&*master, PollFlags::IN)], Some(&timeout)).unwrap() == 1 {
                let mut byte = [0];
                master.read_exact(&mut byte).unwrap();
                self.output.push(byte[0]);
            }
        }
    }

    pub fn answer(&mut self, prompt: &[u8], input: &[u8]) {
        self.read(Duration::from_secs(10), |seen| seen.ends_with(prompt));
        assert!(self.output.ends_with(prompt), "{:?}", self.output);
        assert!(!self.modes().contains(LocalModes::ECHO));
        self.write(input);
        assert!(!String::from_utf8_lossy(&self.output).contains("fictional"));
    }

    pub fn printed(&mut self, text: &str) -> bool {
        let wanted = text.as_bytes();
        self.read(Duration::from_secs(2), |seen| {
            seen.windows(wanted.len()).any(|window| window == wanted)
        });
        let output = String::from_utf8_lossy(&self.output);
        assert!(!output.contains("fictional"), "{output}");
        output.contains(text)
    }
}

pub(super) fn ended(child: &mut Child, within: Duration) -> Option<i32> {
    let until = Instant::now() + within;
    while Instant::now() < until {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    None
}

enum Cancel {
    Key,
    External(Signal),
    HangUp,
    ThenRelease,
    Nothing,
}

#[test]
fn set_cancelled_while_waiting_for_the_vault_lock_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let before = b"A=previous-a\nB=previous-b\n";
    vault(home.path(), &["import", "fixture", "live"], before, 0);
    let external = [
        Signal::INT,
        Signal::TERM,
        Signal::HUP,
        Signal::QUIT,
        Signal::TSTP,
    ];
    let cancels = std::iter::once(Cancel::Key)
        .chain(external.map(Cancel::External))
        .chain([Cancel::HangUp, Cancel::ThenRelease, Cancel::Nothing]);
    for cancel in cancels {
        let lock = File::open(home.path().join(".config/agent-company/vault")).unwrap();
        lock.lock().unwrap();
        let mut terminal = Terminal::open();
        let original = terminal.modes();
        let mut child = terminal.set(home.path(), &["A", "B"]);
        terminal.answer(b"A: ", b"fictional-new-a\n");
        terminal.answer(b"B: ", b"fictional-new-b\n");
        let until = Instant::now() + Duration::from_secs(10);
        while terminal.modes() != original {
            assert!(Instant::now() < until, "terminal was not restored");
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(200));
        assert!(child.try_wait().unwrap().is_none(), "set did not wait");
        match cancel {
            Cancel::Key => terminal.write(&[3]),
            Cancel::External(signal) => kill_process(Pid::from_child(&child), signal).unwrap(),
            Cancel::HangUp => drop(terminal.master.take()),
            Cancel::ThenRelease => {
                kill_process(Pid::from_child(&child), Signal::INT).unwrap();
                lock.unlock().unwrap();
            }
            Cancel::Nothing => {
                drop(lock);
                assert_eq!(ended(&mut child, Duration::from_secs(10)), Some(0));
                matches(home.path(), b"A=fictional-new-a\nB=fictional-new-b\n");
                continue;
            }
        }
        let code = ended(&mut child, Duration::from_secs(10));
        drop(lock);
        assert!(code.is_some(), "cancellation waited for the vault lock");
        if terminal.master.is_some() {
            assert_eq!(code, Some(2));
            assert!(terminal.printed("Input cancelled; nothing changed"));
        }
        matches(home.path(), before);
    }
}
