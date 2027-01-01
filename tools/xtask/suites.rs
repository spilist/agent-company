use super::generated;
use super::heard::{self, Heard, Running};
use super::lanes::machine_dir;
use super::process::{Result, command, stopped};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};

pub const SHARES: usize = 2;

pub fn cpus() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

pub(super) fn plan_suites(cpus: usize, set: Option<&str>) -> (bool, usize) {
    let capacity = cpus * SHARES;
    if generated::overlap_suites(set.is_some(), cpus as u64) {
        return (true, capacity);
    }
    let requested = set.and_then(|n| n.parse().ok()).unwrap_or(6);
    (false, requested.clamp(1, capacity))
}

pub struct Check {
    pub name: String,
    pub dir: PathBuf,
    pub program: String,
    pub args: Vec<String>,
    pub workers: usize,
    pub shares: usize,
    pub suite: String,
}

pub struct Suite {
    pub name: String,
    pub owed: Vec<String>,
}

struct Queue {
    shortest_first: Vec<Check>,
    budget: usize,
    free: usize,
}

impl Queue {
    fn next(&mut self) -> Option<Check> {
        let fits = |check: &Check| check.shares.min(self.budget) <= self.free;
        let at = self.shortest_first.iter().rposition(fits)?;
        let check = self.shortest_first.remove(at);
        self.free -= check.shares.min(self.budget);
        Some(check)
    }

    fn done(&mut self, check: &Check) {
        self.free += check.shares.min(self.budget);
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

fn strip_time(text: &str) -> &str {
    let Some((head, tail)) = text.rsplit_once(" (") else {
        return text;
    };
    let Some(inner) = tail.strip_suffix(')') else {
        return text;
    };
    let number = inner.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = &inner[number.len()..];
    if !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit() || c == '.')
        && matches!(unit, "ms" | "s" | "m" | "h" | "d")
    {
        head
    } else {
        text
    }
}

fn reported(text: &str) -> BTreeMap<String, usize> {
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
        let rest = rest.trim_start();
        Some(if mark == "-" {
            rest.to_owned()
        } else {
            strip_time(rest).to_owned()
        })
    };
    let mut counts = BTreeMap::new();
    let rust_names: Vec<_> = text.lines().filter_map(rust).collect();
    if finished(text).is_some() {
        for name in rust_names {
            *counts.entry(name).or_default() += 1;
        }
    }
    for name in text.lines().filter_map(browser) {
        *counts.entry(name).or_default() += 1;
    }
    counts
}

#[derive(Default)]
struct Outcome {
    passed: bool,
    reported: BTreeMap<String, usize>,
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
    let passed = status.success();
    if !passed {
        eprintln!("{text}");
        if let Some(test) = heard.active()
            && !text.contains("test result: ")
        {
            eprintln!("{} ended inside {test}", check.name);
        }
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
    let dir = machine_dir();
    let known = durations(&dir);
    let last = |check: &Check| known.get(&check.name).copied().unwrap_or(f64::MAX);
    checks.sort_by(|a, b| last(a).total_cmp(&last(b)));
    let total = checks.len();
    let queue = Mutex::new(Queue {
        shortest_first: checks,
        budget,
        free: budget,
    });
    let freed = Condvar::new();
    let ended = Mutex::new(Vec::new());
    let running = Mutex::new(Running::default());
    let everything = Mutex::new(BTreeMap::<String, BTreeMap<String, usize>>::new());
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
            let suite = all.entry(check.suite.clone()).or_default();
            for (name, count) in reported {
                *suite.entry(name).or_default() += count;
            }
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

fn gaps(suites: &[Suite], reported: &BTreeMap<String, BTreeMap<String, usize>>) -> Vec<String> {
    let none = BTreeMap::new();
    let mut gaps = Vec::new();
    for suite in suites {
        let actual = reported.get(&suite.name).unwrap_or(&none);
        let mut expected = BTreeMap::new();
        for name in &suite.owed {
            *expected.entry(name.clone()).or_insert(0) += 1;
        }
        for (name, want) in &expected {
            let got = actual.get(name).copied().unwrap_or(0);
            for _ in got..*want {
                gaps.push(format!("{} {name} (missing)", suite.name));
            }
        }
        for (name, got) in actual {
            let want = expected.get(name).copied().unwrap_or(0);
            for _ in want..*got {
                gaps.push(format!("{} {name} (extra or repeated)", suite.name));
            }
        }
    }
    gaps
}

fn gap_cases() -> Result {
    let check = |line: &str| Check {
        name: "playwright".into(),
        dir: PathBuf::from("."),
        program: "%s\\n".into(),
        args: vec![line.into()],
        workers: 2,
        shares: 4,
        suite: "playwright".into(),
    };
    let said = |line: &str| {
        attempt(&check(line), Path::new("printf"), &Heard::default())
            .map(|outcome| outcome.reported)
    };
    let title = "tests/a.spec.ts:3:1 › one";
    let line = format!("  ✓  1 {title} (1.0s)");
    assert_eq!(
        said(&format!("{line}\n{line}"))?,
        BTreeMap::from([(title.into(), 2)])
    );
    let suite = Suite {
        name: "ac_cli".into(),
        owed: vec!["a::b".into()],
    };
    let wrong = BTreeMap::from([(
        "ac_cli".to_owned(),
        BTreeMap::from([("a::bc".to_owned(), 1)]),
    )]);
    assert_eq!(
        gaps(&[suite], &wrong),
        ["ac_cli a::b (missing)", "ac_cli a::bc (extra or repeated)"]
    );
    Ok(())
}

pub(super) fn cases() -> Result {
    gap_cases()?;
    heard::cases()?;
    let check = |name: &str, shares| Check {
        name: name.into(),
        dir: PathBuf::new(),
        program: String::new(),
        args: Vec::new(),
        workers: 1,
        shares,
        suite: String::new(),
    };
    let (process, unit, part) = (1, SHARES, 2 * SHARES);
    let budget = unit * 10;
    let mut queue = Queue {
        shortest_first: vec![
            check("process", process),
            check("browser-a", part),
            check("browser-b", part),
            check("browser-c", part),
            check("browser-d", part),
            check("browser-e", part),
            check("browser-f", part),
        ],
        budget,
        free: budget,
    };
    let started: Vec<_> = std::iter::from_fn(|| queue.next()).collect();
    let names: Vec<_> = started.iter().map(|check| &*check.name).collect();
    assert_eq!(
        (names, queue.free),
        (
            vec![
                "browser-f",
                "browser-e",
                "browser-d",
                "browser-c",
                "browser-b"
            ],
            0
        )
    );
    queue.done(&started[0]);
    assert_eq!(queue.next().unwrap().name, "browser-a");
    let mut narrow = Queue {
        shortest_first: vec![check("process", process), check("part", part)],
        budget: 3,
        free: 3,
    };
    let wide = narrow.next().unwrap();
    assert_eq!((wide.name.as_str(), narrow.free), ("part", 0));
    assert!(narrow.next().is_none());
    narrow.done(&wide);
    assert_eq!(narrow.next().unwrap().name, "process");
    Ok(())
}
