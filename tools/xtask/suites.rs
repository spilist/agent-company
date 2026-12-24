use super::{
    Result, command, env, fs,
    generated::browser_workers,
    heard::{self, Heard, Running},
    overlap::stopped,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};

pub const SHARES: usize = 2;

pub struct Check {
    pub name: String,
    pub dir: PathBuf,
    pub program: String,
    pub args: Vec<String>,
    pub workers: usize,
    pub browsers: usize,
    pub shares: usize,
    pub suite: String,
    pub owed: Vec<String>,
}

pub struct Suite {
    pub name: String,
    pub owed: Vec<String>,
}

struct Queue {
    shortest_first: Vec<Check>,
    budget: usize,
    free: usize,
    browsers: usize,
}

impl Queue {
    fn next(&mut self) -> Option<Check> {
        let alone = self.shortest_first.iter().all(|check| check.browsers > 0);
        let limit = browser_workers() as usize * (1 + usize::from(alone));
        let at = self.shortest_first.iter().rposition(|check| {
            check.shares.min(self.budget) <= self.free
                && (check.browsers == 0 || self.browsers + check.browsers <= limit)
        })?;
        let check = self.shortest_first.remove(at);
        self.free -= check.shares.min(self.budget);
        self.browsers += check.browsers;
        Some(check)
    }

    fn done(&mut self, check: &Check) {
        self.free += check.shares.min(self.budget);
        self.browsers -= check.browsers;
    }
}

pub fn finished(text: &str) -> Option<(usize, usize)> {
    let mut last = text.lines().rev();
    let last = last.find_map(|line| line.trim_start().strip_prefix("test result: ok. "))?;
    let count = |word: &str| {
        let mut parts = last.split("; ");
        parts.find_map(|part| part.strip_suffix(word)?.trim().parse().ok())
    };
    Some((count(" passed")?, count(" ignored")?))
}

fn reported(text: &str) -> BTreeSet<String> {
    let rust = |line: &str| {
        let (name, _) = line.strip_prefix("test ")?.split_once(" ... ")?;
        Some(name.trim_end_matches(" - should panic").to_owned())
    };
    let browser = |line: &str| {
        let (mark, rest) = line.trim().split_once(' ')?;
        let (at, rest) = rest.trim_start().split_once(' ')?;
        if !["✓", "✘", "-"].contains(&mark) || at.parse::<usize>().is_err() {
            return None;
        }
        let (place, _) = rest.trim_start().split_once(" › ")?;
        Some(place.rsplitn(3, ':').nth(2)?.to_owned())
    };
    let mut names: BTreeSet<_> = text.lines().filter_map(rust).collect();
    if finished(text).is_none_or(|(passed, ignored)| passed + ignored != names.len()) {
        names.clear();
    }
    names.extend(text.lines().filter_map(browser));
    names
}

fn missing(owed: &[String], reported: &BTreeSet<String>) -> Vec<String> {
    let absent = owed.iter().filter(|name| !reported.contains(*name));
    absent.cloned().collect()
}

#[derive(Default)]
struct Outcome {
    passed: bool,
    reported: BTreeSet<String>,
    unrun: Vec<String>,
}

fn unrun(text: &str) -> Vec<String> {
    let rust = |line: &str| {
        let (name, end) = line.strip_prefix("test ")?.rsplit_once(" ... ")?;
        end.starts_with("ignored").then(|| name.to_owned())
    };
    let browser = |line: &str| {
        let (at, name) = line.strip_prefix('-')?.trim_start().split_once(' ')?;
        at.parse::<usize>()
            .ok()
            .map(|_| name.trim_start().to_owned())
    };
    let mut names: Vec<_> = text
        .lines()
        .filter_map(|line| rust(line.trim()).or_else(|| browser(line.trim())))
        .collect();
    let counted = text.lines().filter_map(|line| {
        let words: Vec<_> = line
            .split([' ', ';'])
            .filter(|word| !word.is_empty())
            .collect();
        let at = words
            .iter()
            .position(|word| ["ignored", "skipped"].contains(word))?;
        let summary = line.starts_with("test result:") || words.len() == 2;
        words
            .get(at.checked_sub(1)?)?
            .parse::<usize>()
            .ok()
            .filter(|_| summary)
    });
    for _ in names.len()..counted.sum() {
        names.push("unnamed".into());
    }
    names
}

fn attempt(check: &Check, launcher: &Path, heard: &Heard) -> Result<Outcome> {
    let mut cmd = command(launcher.to_str().ok_or("Invalid checkout path")?);
    cmd.current_dir(&check.dir)
        .env("RUST_TEST_THREADS", check.workers.to_string())
        .arg(&check.program)
        .args(&check.args);
    let status = heard.listen(&mut cmd, false)?;
    if stopped() {
        return Err("Stopped".into());
    }
    let text = heard.text();
    let reported = reported(&text);
    let missing = missing(&check.owed, &reported);
    let passed = status.success() && missing.is_empty();
    if !passed {
        eprintln!("{text}");
        if let Some(test) = heard.active()
            && !text.contains("test result: ")
        {
            eprintln!("{} ended inside {test}", check.name);
        }
    }
    if !missing.is_empty() {
        eprintln!("{} did not report {}", check.name, missing.join(", "));
    }
    Ok(Outcome {
        passed,
        reported,
        unrun: unrun(&text),
    })
}

fn durations(dir: &Path) -> BTreeMap<String, f64> {
    let text = fs::read(dir.join("check-seconds.json")).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

fn learn(dir: &Path, passed: BTreeMap<String, f64>) -> Result {
    let mut known = durations(dir);
    known.extend(passed);
    let file = tempfile::NamedTempFile::new_in(dir)?;
    fs::write(file.path(), serde_json::to_vec(&known)?)?;
    file.persist(dir.join("check-seconds.json"))?;
    Ok(())
}

pub fn run(
    mut checks: Vec<Check>,
    suites: &[Suite],
    budget: usize,
    mut skipped: Vec<String>,
) -> Result {
    let launcher = env::current_dir()?.join("target/isolated");
    let dir = super::verify::machine_dir();
    let known = durations(&dir);
    let last = |check: &Check| known.get(&check.name).copied().unwrap_or(f64::MAX);
    checks.sort_by(|a, b| last(a).total_cmp(&last(b)));
    let total = checks.len();
    let queue = Mutex::new(Queue {
        shortest_first: checks,
        budget,
        free: budget,
        browsers: 0,
    });
    let freed = Condvar::new();
    let ended = Mutex::new(Vec::new());
    let running = Mutex::new(Running::default());
    let everything = Mutex::new(BTreeMap::<String, BTreeSet<String>>::new());
    let work = || {
        loop {
            let mut state = queue.lock().unwrap();
            let check = loop {
                if state.shortest_first.is_empty() {
                    return;
                }
                if let Some(check) = state.next() {
                    break check;
                }
                state = freed.wait(state).unwrap();
            };
            drop(state);
            let start = Instant::now();
            eprintln!("started {}", check.name);
            let heard = running.lock().unwrap().begin(&check.name, start);
            let outcome = attempt(&check, &launcher, &heard);
            if stopped() {
                queue.lock().unwrap().shortest_first.clear();
                freed.notify_all();
                return;
            }
            let Outcome {
                passed,
                reported,
                unrun,
            } = outcome
                .inspect_err(|error| eprintln!("{error}"))
                .unwrap_or_default();
            let mut all = everything.lock().unwrap();
            all.entry(check.suite.clone()).or_default().extend(reported);
            drop(all);
            running.lock().unwrap().end(&check.name);
            let seconds = start.elapsed().as_secs_f64();
            let word = if passed { "passed" } else { "FAILED" };
            eprintln!("{word} {} in {seconds:.1}s", check.name);
            queue.lock().unwrap().done(&check);
            freed.notify_all();
            let unrun = unrun.iter().map(|test| format!("{}: {test}", check.name));
            let unrun: Vec<_> = unrun.collect();
            ended
                .lock()
                .unwrap()
                .push((check.name, passed, seconds, unrun));
        }
    };
    const MINUTE: Duration = Duration::from_secs(60);
    std::thread::scope(|scope| {
        let (alive, all_ended) = mpsc::channel::<()>();
        for _ in 0..budget.max(1) {
            let alive = alive.clone();
            scope.spawn(move || {
                work();
                drop(alive);
            });
        }
        drop(alive);
        let mut told = Instant::now();
        while all_ended.recv_timeout(heard::TICK) == Err(mpsc::RecvTimeoutError::Timeout) {
            let mut running = running.lock().unwrap();
            let now = Instant::now();
            for line in running.slow(now) {
                eprintln!("{line}");
            }
            if now.duration_since(told) < MINUTE {
                continue;
            }
            told = now;
            let late = running.overdue(now, MINUTE);
            if !late.is_empty() {
                eprintln!("still running: {}", late.join(", "));
            }
        }
    });
    let ended = ended.into_inner().unwrap();
    let passed = ended.iter().filter(|end| end.1);
    let passed = passed.map(|(name, _, seconds, _)| (name.clone(), *seconds));
    if let Err(error) = learn(&dir, passed.collect()) {
        eprintln!("The next run cannot start its longest checks first: {error}");
    }
    skipped.extend(ended.iter().flat_map(|end| end.3.clone()));
    for name in &skipped {
        eprintln!("not run: {name}");
    }
    let failed: Vec<_> = ended
        .iter()
        .filter(|end| !end.1)
        .map(|end| &*end.0)
        .collect();
    if !failed.is_empty() || ended.len() != total {
        return Err(format!(
            "{} of {total} checks ended and {} failed: {}",
            ended.len(),
            failed.len(),
            failed.join(", ")
        )
        .into());
    }
    let gaps = gaps(suites, &everything.into_inner().unwrap());
    if !gaps.is_empty() {
        return Err(format!(
            "Every check passed, but these did not run: {}",
            gaps.join(", ")
        )
        .into());
    }
    eprintln!(
        "Passed {total} checks; {} tests or files not run",
        skipped.len()
    );
    Ok(())
}

fn gaps(suites: &[Suite], reported: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let none = BTreeSet::new();
    let gap = |suite: &Suite| {
        let reported = reported.get(&suite.name).unwrap_or(&none);
        let missing = missing(&suite.owed, reported).into_iter();
        missing
            .map(|test| format!("{} {test}", suite.name))
            .collect::<Vec<_>>()
    };
    suites.iter().flat_map(gap).collect()
}

fn gap_cases() -> Result {
    let said = |line: &str, owed: &str| {
        attempt(
            &Check {
                name: format!("playwright {owed}"),
                dir: PathBuf::from("."),
                program: "%s\\n".into(),
                args: vec![line.into()],
                workers: 2,
                browsers: 2,
                shares: 4,
                suite: "playwright".into(),
                owed: vec![owed.into()],
            },
            Path::new("printf"),
            &Heard::default(),
        )
    };
    let ran = "  ✓  1 tests/theme.spec.ts:3:1 › the plus file stays out (1.0s)";
    assert!(said(ran, "tests/theme.spec.ts")?.passed);
    assert!(
        !said(ran, "tests/theme+.spec.ts")?.passed,
        "another file ran"
    );
    assert!(!said("", "tests/theme.spec.ts")?.passed, "nothing ran");
    let one = "\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out";
    let noisy = "test a::b ... child's words\nok\n";
    for line in ["test a::b ... ok\n", noisy] {
        assert!(said(&format!("{line}{one}"), "a::b")?.passed, "{line}");
        assert!(!said(line, "a::b")?.passed, "the harness never finished");
    }
    assert!(!said("test a::b ... ", "a::b")?.passed, "the test left");
    assert!(!said(&format!("test a::bc ... ok\n{one}"), "a::b")?.passed);
    let two = "test a ... ok\ntest b ... ";
    assert!(reported(&format!("{two}{one}")).is_empty());

    let parts = [
        "Part 1/2: 2 of 4 tests\ntest a::b ... ok\ntest c - should panic ... ok\n\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured\n",
        "Part 2/2: 1 of 4 tests\ntest d ... ignored, by hand\n\ntest result: ok. 0 passed; 0 failed; 1 ignored; 0 measured\n",
    ];
    let ran = |parts: &[&str]| {
        let ran = parts.iter().flat_map(|part| reported(part)).collect();
        BTreeMap::from([("ac_cli".to_owned(), ran)])
    };
    let suite = |owed: &[&str]| Suite {
        name: "ac_cli".into(),
        owed: owed.iter().map(ToString::to_string).collect(),
    };
    assert!(gaps(&[suite(&["a::b", "c", "d"])], &ran(&parts)).is_empty());
    let owed = [suite(&["a::b", "c", "d", "e"])];
    assert_eq!(gaps(&owed, &ran(&parts)), ["ac_cli e"]);
    assert_eq!(gaps(&owed, &ran(&parts[..1])), ["ac_cli d", "ac_cli e"]);
    assert_eq!(gaps(&owed, &BTreeMap::new()).len(), 4);
    Ok(())
}

fn hang_cases() -> Result {
    let temp = tempfile::tempdir()?;
    let (said, held) = (temp.path().join("said"), temp.path().join("held"));
    fs::write(
        &said,
        "running 2 tests\ntest a::first ... ok\ntest a::second ... ",
    )?;
    super::run(command("mkfifo").arg(&held))?;
    let path = |path: &Path| path.to_string_lossy().into_owned();
    let check = Check {
        name: "ac_cli --part=1/8".into(),
        dir: PathBuf::from("."),
        program: path(&said),
        args: vec![path(&held)],
        workers: 1,
        browsers: 0,
        shares: 1,
        suite: "ac_cli".into(),
        owed: vec!["a::second".into()],
    };
    let (start, second) = (Instant::now(), Duration::from_secs(1));
    let mut running = Running::default();
    let heard = running.begin(&check.name, start);
    std::thread::scope(|scope| -> Result {
        let hung = scope.spawn(|| attempt(&check, Path::new("cat"), &heard));
        while heard.active().is_none() && start.elapsed() < 20 * second {
            std::thread::sleep(second / 100);
        }
        let late = running.overdue(start + second, second);
        let quiet = running.slow(start);
        let slow = running.slow(start + 10 * second);
        let again = running.slow(start + 20 * second);
        fs::write(&held, "")?;
        assert!(!hung.join().unwrap()?.passed);
        assert_eq!(late, ["ac_cli --part=1/8 for 1s in a::second"]);
        assert_eq!(slow, ["ac_cli --part=1/8 is still in a::second"]);
        assert!(quiet.is_empty() && again.is_empty());
        Ok(())
    })?;
    assert!(running.overdue(start, second).is_empty(), "too early");
    running.end(&check.name);
    assert!(running.overdue(start + second, second).is_empty());
    Ok(())
}

pub(super) fn cases() -> Result {
    super::passed::cases()?;
    gap_cases()?;
    heard::cases()?;
    hang_cases()?;
    super::formal::cases()?;
    super::prepare::cases()?;
    super::overlord::cases()?;
    super::overlap::cases()?;
    let check = |name: &str, browsers: usize, shares| Check {
        name: name.into(),
        dir: PathBuf::new(),
        program: String::new(),
        args: Vec::new(),
        workers: 1,
        browsers,
        shares,
        suite: String::new(),
        owed: Vec::new(),
    };
    let mut specs: Vec<_> = ["a", "b", "c", "d", "e"]
        .map(|name| check(name, 2, 4))
        .into();
    specs.insert(0, check("test", 0, 1));
    let mut queue = Queue {
        shortest_first: specs,
        budget: 22,
        free: 22,
        browsers: 0,
    };
    let mut started = Vec::new();
    while let Some(check) = queue.next() {
        started.push(check);
    }
    let names: Vec<_> = started.iter().map(|check| &*check.name).collect();
    assert_eq!(names, ["e", "d", "test", "c", "b"]);
    assert_eq!((queue.free, queue.browsers), (22 - 17, 8));
    assert!(queue.next().is_none());
    queue.done(&started[0]);
    assert_eq!(queue.next().unwrap().name, "a");
    let mut narrow = Queue {
        shortest_first: vec![check("test", 0, 1), check("wide", 2, 4)],
        budget: 3,
        free: 3,
        browsers: 0,
    };
    assert_eq!(narrow.next().unwrap().name, "wide");
    assert!(narrow.next().is_none());

    let rust = "running 3 tests\ntest a::b ... ok\ntest c ... ignored, macOS only\ntest d ... ignored\n\ntest result: ok. 1 passed; 0 failed; 2 ignored; 0 measured; 9 filtered out\n";
    assert_eq!(unrun(rust), ["c", "d"]);
    let browser = "Running 3 tests using 2 workers\n\n  ✓  1 tests/x.spec.ts:3:1 › keeps the skipped row (1.0s)\n  -  2 tests/x.spec.ts:9:1 › proxy owner\n\n  2 skipped\n  1 passed (2.0s)\n";
    assert_eq!(
        unrun(browser),
        ["tests/x.spec.ts:9:1 › proxy owner", "unnamed"]
    );
    let temp = tempfile::tempdir()?;
    assert!(durations(temp.path()).is_empty());
    for (name, seconds) in [("a", 1.0), ("b", 2.0), ("a", 3.0)] {
        learn(temp.path(), BTreeMap::from([(name.into(), seconds)]))?;
    }
    let known = BTreeMap::from([("a".into(), 3.0), ("b".into(), 2.0)]);
    assert_eq!(durations(temp.path()), known);
    fs::write(temp.path().join("check-seconds.json"), "cut off")?;
    assert!(durations(temp.path()).is_empty());
    Ok(())
}
