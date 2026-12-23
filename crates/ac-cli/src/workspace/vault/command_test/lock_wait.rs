use super::{matches, vault};
use rustix::{
    event::{PollFd, PollFlags, poll},
    process::{Pid, Signal, kill_process},
    pty::{OpenptFlags, grantpt, ioctl_tiocgptpeer, openpt, unlockpt},
    termios::{InputModes, LocalModes, SpecialCodeIndex, tcgetattr},
};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
    process::{Child, Command},
    time::{Duration, Instant},
};

struct Terminal {
    master: Option<File>,
    slave: File,
    output: Vec<u8>,
}

impl Terminal {
    fn open() -> Self {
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

    fn modes(&self) -> (LocalModes, InputModes, u8, u8) {
        let t = tcgetattr(&self.slave).unwrap();
        (
            t.local_modes,
            t.input_modes,
            t.special_codes[SpecialCodeIndex::VMIN],
            t.special_codes[SpecialCodeIndex::VTIME],
        )
    }

    fn write(&self, bytes: &[u8]) {
        self.master.as_ref().unwrap().write_all(bytes).unwrap();
    }

    fn set(&self, home: &Path, names: &[&str]) -> Child {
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

    fn answer(&mut self, prompt: &[u8], input: &[u8]) {
        self.read(Duration::from_secs(10), |seen| seen.ends_with(prompt));
        assert!(self.output.ends_with(prompt), "{:?}", self.output);
        assert!(!self.modes().0.contains(LocalModes::ECHO));
        self.write(input);
        assert!(!String::from_utf8_lossy(&self.output).contains("fictional"));
    }

    fn printed(&mut self, text: &str) -> bool {
        let wanted = text.as_bytes();
        self.read(Duration::from_secs(2), |seen| {
            seen.windows(wanted.len()).any(|window| window == wanted)
        });
        let output = String::from_utf8_lossy(&self.output);
        assert!(!output.contains("fictional"), "{output}");
        output.contains(text)
    }
}

fn ended(child: &mut Child, within: Duration) -> Option<i32> {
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
    AtEnter,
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
    let cancels = [Cancel::AtEnter, Cancel::Key]
        .into_iter()
        .chain(external.map(Cancel::External))
        .chain([Cancel::HangUp, Cancel::ThenRelease, Cancel::Nothing]);
    for cancel in cancels {
        let lock = File::open(home.path().join(".config/agent-company/vault")).unwrap();
        lock.lock().unwrap();
        let mut terminal = Terminal::open();
        let original = terminal.modes();
        let mut child = terminal.set(home.path(), &["A", "B"]);
        terminal.answer(b"A: ", b"fictional-new-a\n");
        if matches!(cancel, Cancel::AtEnter) {
            terminal.answer(b"B: ", b"fictional-new-b\r\x03");
            assert_eq!(ended(&mut child, Duration::from_secs(10)), Some(2));
            assert_eq!(terminal.modes(), original);
            drop(lock);
            matches(home.path(), before);
            continue;
        }
        terminal.answer(b"B: ", b"fictional-new-b\n");
        let until = Instant::now() + Duration::from_secs(10);
        while terminal.modes() != original {
            assert!(Instant::now() < until, "terminal was not restored");
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(200));
        assert!(child.try_wait().unwrap().is_none(), "set did not wait");
        match cancel {
            Cancel::AtEnter => unreachable!(),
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
                terminal.read(Duration::from_millis(500), |_| false);
                assert!(terminal.printed("\"A\":true"));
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

#[test]
fn hidden_paste_reaches_the_receiver_in_full() {
    let home = tempfile::tempdir().unwrap();
    let mut terminal = Terminal::open();
    let original = terminal.modes();
    let mut child = terminal.set(home.path(), &["A"]);
    let value = "x".repeat(5000);
    terminal.answer(b"A: ", format!("{value}\r").as_bytes());
    assert_eq!(ended(&mut child, Duration::from_secs(10)), Some(0));
    assert_eq!(terminal.modes(), original);
    terminal.read(Duration::from_millis(500), |_| false);
    assert!(!String::from_utf8_lossy(&terminal.output).contains("xxxx"));
    let actual =
        ac_cli::workspace::vault::optional_setting(home.path(), "fixture", "live", "A").unwrap();
    assert!(actual.as_ref() == Some(&value));
    matches(home.path(), format!("A={value}\n").as_bytes());
}

#[test]
fn overflow_stays_hidden_until_enter_and_preserves_the_document() {
    let home = tempfile::tempdir().unwrap();
    let before = b"A=previous\n";
    vault(home.path(), &["import", "fixture", "live"], before, 0);
    let mut terminal = Terminal::open();
    let original = terminal.modes();
    let mut child = terminal.set(home.path(), &["A"]);
    terminal.answer(b"A: ", &vec![b'x'; 1024 * 1024 + 1]);
    std::thread::sleep(Duration::from_millis(100));
    assert!(child.try_wait().unwrap().is_none());
    terminal.write(b"fictional-suffix\r");
    assert_eq!(ended(&mut child, Duration::from_secs(10)), Some(2));
    assert!(terminal.printed("nothing changed"));
    assert_eq!(terminal.modes(), original);
    matches(home.path(), before);
}

#[test]
fn set_cancels_without_enter_and_restores_the_terminal() {
    let home = tempfile::tempdir().unwrap();
    let before = b"KEEP=prior\n";
    vault(home.path(), &["import", "fixture", "live"], before, 0);
    enum Cancellation {
        Key(u8),
        External(Signal),
    }
    use Cancellation::{External, Key};
    for event in [
        Key(3),
        Key(4),
        External(Signal::INT),
        External(Signal::TERM),
        External(Signal::HUP),
    ] {
        let mut terminal = Terminal::open();
        let original = terminal.modes();
        let mut child = terminal.set(home.path(), &["A", "B"]);
        terminal.answer(b"A: ", b"fictional-first\n");
        terminal.answer(b"B: ", b"fictional-second");
        match event {
            Key(byte) => terminal.write(&[byte]),
            External(sig) => kill_process(Pid::from_child(&child), sig).unwrap(),
        }
        let code = ended(&mut child, Duration::from_secs(10));
        assert_eq!(code, Some(2), "cancellation waited for Enter");
        assert_eq!(terminal.modes(), original);
        terminal.write(b"next-input\r");
        let mut line = [0u8; 11];
        (&terminal.slave).read_exact(&mut line).unwrap();
        assert_eq!(&line, b"next-input\n");
        matches(home.path(), before);
    }
    vault(
        home.path(),
        &["set", "fixture", "live", "A"],
        b"resumed\n",
        0,
    );
    matches(home.path(), b"A=resumed\nKEEP=prior\n");
}
