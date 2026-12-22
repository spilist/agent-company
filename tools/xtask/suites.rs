use super::{Result, command, env, fs, generated::browser_workers};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::Instant,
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

fn attempt(check: &Check, launcher: &Path) -> Result<bool> {
    let done = command(launcher.to_str().ok_or("Invalid checkout path")?)
        .current_dir(&check.dir)
        .env("RUST_TEST_THREADS", check.workers.to_string())
        .arg(&check.program)
        .args(&check.args)
        .output()?;
    if !done.status.success() {
        let text = [done.stdout, done.stderr].concat();
        eprintln!("{}", String::from_utf8_lossy(&text));
    }
    Ok(done.status.success())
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

pub fn run(mut checks: Vec<Check>, budget: usize) -> Result {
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
            let passed = attempt(&check, &launcher).unwrap_or_else(|error| {
                eprintln!("{error}");
                false
            });
            let seconds = start.elapsed().as_secs_f64();
            let word = if passed { "passed" } else { "FAILED" };
            eprintln!("{word} {} in {seconds:.1}s", check.name);
            queue.lock().unwrap().done(&check);
            freed.notify_all();
            ended.lock().unwrap().push((check.name, passed, seconds));
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..budget.max(1) {
            scope.spawn(work);
        }
    });
    let ended = ended.into_inner().unwrap();
    let passed = ended.iter().filter(|end| end.1);
    let passed = passed.map(|(name, _, seconds)| (name.clone(), *seconds));
    if let Err(error) = learn(&dir, passed.collect()) {
        eprintln!("The next run cannot start its longest checks first: {error}");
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
    eprintln!("Passed {total} checks");
    Ok(())
}

pub(super) fn cases() -> Result {
    let check = |name: &str, browsers: usize, shares| Check {
        name: name.into(),
        dir: PathBuf::new(),
        program: String::new(),
        args: Vec::new(),
        workers: 1,
        browsers,
        shares,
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
