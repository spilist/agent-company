use super::Result;
use std::{
    collections::BTreeMap,
    io::{self, Read, Write as _},
    process::{Command, ExitStatus, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const TICK: Duration = Duration::from_secs(5);
const SLOW: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Heard {
    out: Mutex<Vec<u8>>,
    err: Mutex<Vec<u8>>,
}

impl Heard {
    pub fn listen(&self, cmd: &mut Command, aloud: bool) -> Result<ExitStatus> {
        if super::overlap::stopped() {
            return Err("Stopped".into());
        }
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let out = child.stdout.take().ok_or("No output pipe")?;
        let err = child.stderr.take().ok_or("No error pipe")?;
        std::thread::scope(|scope| {
            let other = scope.spawn(|| keep(out, &self.out, aloud));
            keep(err, &self.err, aloud)?;
            other.join().map_err(|_| "The output reader stopped")??;
            Ok(child.wait()?)
        })
    }

    pub fn text(&self) -> String {
        let text = [&self.out, &self.err].map(|held| held.lock().unwrap().clone());
        String::from_utf8_lossy(&text.join(&b'\n')).into_owned()
    }

    pub fn active(&self) -> Option<String> {
        unfinished(&self.text())
    }
}

fn keep(mut from: impl Read, held: &Mutex<Vec<u8>>, aloud: bool) -> io::Result<()> {
    let mut chunk = [0; 8192];
    loop {
        let size = match from.read(&mut chunk) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            size => size?,
        };
        if size == 0 {
            return Ok(());
        }
        held.lock().unwrap().extend(&chunk[..size]);
        if aloud {
            io::stderr().write_all(&chunk[..size])?;
        }
    }
}

pub fn unfinished(text: &str) -> Option<String> {
    let begun = |line: &str| {
        let (name, end) = line.strip_prefix("test ")?.split_once(" ... ")?;
        let over = ["ok", "FAILED"].contains(&end) || end.starts_with("ignored");
        (!over).then(|| name.trim_end_matches(" - should panic").to_owned())
    };
    text.lines().rev().find_map(begun)
}

struct Entry {
    start: Instant,
    heard: Arc<Heard>,
    test: Option<(String, Instant)>,
    told: bool,
}

#[derive(Default)]
pub struct Running(BTreeMap<String, Entry>);

impl Running {
    pub fn begin(&mut self, name: &str, start: Instant) -> Arc<Heard> {
        let heard = Arc::<Heard>::default();
        self.0.insert(
            name.into(),
            Entry {
                start,
                heard: heard.clone(),
                test: None,
                told: false,
            },
        );
        heard
    }

    pub fn end(&mut self, name: &str) {
        self.0.remove(name);
    }

    pub fn slow(&mut self, now: Instant) -> Vec<String> {
        let mut told = Vec::new();
        for (name, entry) in &mut self.0 {
            let active = entry.heard.active().filter(|test| !name.contains(test));
            if active.as_ref() != entry.test.as_ref().map(|(test, _)| test) {
                entry.test = active.map(|test| (test, now));
                entry.told = false;
            }
            if let Some((test, since)) = &entry.test
                && !entry.told
                && now.duration_since(*since) >= SLOW
            {
                told.push(format!("{name} is still in {test}"));
                entry.told = true;
            }
        }
        told
    }

    pub fn overdue(&self, now: Instant, after: Duration) -> Vec<String> {
        let late = self
            .0
            .iter()
            .filter(|(_, entry)| now.duration_since(entry.start) >= after);
        late.map(|(name, entry)| {
            let waited = now.duration_since(entry.start).as_secs();
            let active = entry.heard.active().filter(|test| !name.contains(test));
            let within = active.map_or(String::new(), |test| format!(" in {test}"));
            format!("{name} for {waited}s{within}")
        })
        .collect()
    }
}

pub fn cases() -> Result {
    let some = |name: &str| Some(name.to_owned());
    for (text, active) in [
        ("running 2 tests\ntest a ... ok\ntest b ... ", some("b")),
        ("test a ... ok\ntest b ... child's words\nmore\n", some("b")),
        ("test b - should panic ... ", some("b")),
        ("test a ... ok\ntest c ... ignored, by hand\n", None),
        ("test a ... FAILED\n\ntest result: FAILED. 0 passed\n", None),
        ("", None),
    ] {
        assert_eq!(unfinished(text), active, "{text}");
    }
    Ok(())
}
