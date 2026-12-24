use super::{Result, env, fs, generated::verify_reuse};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

const KEPT_SECONDS: u64 = 24 * 60 * 60;
const RECORDS: &str = "target/passed";

pub struct Book {
    dir: PathBuf,
    forced: bool,
    hosted: bool,
}

#[derive(Clone, Copy)]
pub struct Counts {
    pub ran: usize,
    pub reused: usize,
    pub doubted: usize,
}

static COUNTS: Mutex<Counts> = Mutex::new(Counts {
    ran: 0,
    reused: 0,
    doubted: 0,
});

pub fn counts() -> Counts {
    *COUNTS.lock().unwrap()
}

impl Counts {
    pub fn told(&self) -> String {
        format!(
            "Models: {} ran, {} reused an earlier pass; {} passed only after failing on the same inputs. No other check is reused.",
            self.ran, self.reused, self.doubted
        )
    }
}

pub fn hosted() -> bool {
    let set = |name: &&str| env::var_os(name).is_some();
    ["CI", "GITHUB_ACTIONS"].iter().any(set)
}

pub fn digest(reads: &[PathBuf], settings: &str) -> Result<String> {
    let mut hash = Sha256::new();
    let mut add = |bytes: &[u8]| {
        hash.update(bytes.len().to_le_bytes());
        hash.update(bytes);
    };
    add(settings.as_bytes());
    let mut reads = reads.to_vec();
    reads.sort();
    for path in reads {
        add(path.as_os_str().as_encoded_bytes());
        add(&fs::read(path)?);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs())
}

impl Book {
    pub fn open() -> Self {
        let forced = env::var_os("AC_VERIFY_NO_REUSE").is_some_and(|value| !value.is_empty());
        Self::at(Path::new(RECORDS), forced, hosted())
    }

    pub fn at(dir: &Path, forced: bool, hosted: bool) -> Self {
        let dir = dir.to_owned();
        Self {
            dir,
            forced,
            hosted,
        }
    }

    fn change<T>(&self, name: &str, work: impl FnOnce(&mut Value) -> T) -> Result<T> {
        fs::create_dir_all(&self.dir)?;
        let lock = fs::File::create(self.dir.join("lock"))?;
        lock.lock()?;
        let file = self.dir.join(format!("{}.json", name.replace('/', "-")));
        let empty = || json!({"passed": null, "failed": {}});
        let mut record = match fs::read(&file) {
            Ok(text) => serde_json::from_slice(&text)
                .ok()
                .filter(|record: &Value| record["failed"].is_object())
                .unwrap_or_else(|| {
                    eprintln!("The record of model {name} is damaged and counts as no pass");
                    empty()
                }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => empty(),
            Err(error) => return Err(error.into()),
        };
        let done = work(&mut record);
        let temp = tempfile::NamedTempFile::new_in(&self.dir)?;
        fs::write(temp.path(), serde_json::to_vec(&record)?)?;
        temp.persist(file)?;
        Ok(done)
    }

    pub fn stands(&self, name: &str, inputs: &str) -> Result<bool> {
        if self.hosted {
            return Ok(false);
        }
        let forced = self.forced;
        self.change(name, |record| {
            let passed = &record["passed"];
            let age = passed["at"].as_u64().and_then(|at| now().checked_sub(at));
            verify_reuse(
                passed["inputs"] == inputs,
                record["failed"][inputs].is_null(),
                age.is_some_and(|age| age < KEPT_SECONDS),
                !forced,
            )
        })
    }

    fn failed(&self, name: &str, inputs: &[&str]) -> Result {
        self.change(name, |record| {
            record["passed"] = Value::Null;
            for inputs in inputs {
                record["failed"][*inputs] = now().into();
            }
        })
    }

    fn passed(&self, name: &str, inputs: &str) -> Result<bool> {
        self.change(name, |record| {
            let doubted = !record["failed"][inputs].is_null();
            record["passed"] = if doubted {
                Value::Null
            } else {
                json!({"at": now(), "inputs": inputs})
            };
            doubted
        })
    }

    pub fn check(
        &self,
        name: &str,
        reuse: bool,
        inputs: impl Fn() -> Result<String>,
        work: impl FnOnce() -> Result,
    ) -> Result {
        if self.hosted {
            self.change(name, |record| record["passed"] = Value::Null)?;
            let done = work();
            if done.is_err() {
                self.failed(name, &[&inputs()?])?;
            }
            return done;
        }
        let before = inputs()?;
        if reuse && self.stands(name, &before)? {
            COUNTS.lock().unwrap().reused += 1;
            eprintln!("reused model {name}");
            return Ok(());
        }
        self.change(name, |record| record["passed"] = Value::Null)?;
        COUNTS.lock().unwrap().ran += 1;
        let done = work();
        let after = inputs()?;
        if super::overlap::stopped() {
            return done;
        }
        if done.is_err() {
            self.failed(name, &[&before, &after])?;
            return done;
        }
        if before != after {
            eprintln!("ran model {name}; not kept: its inputs changed during the run");
        } else if self.passed(name, &after)? {
            COUNTS.lock().unwrap().doubted += 1;
            eprintln!("ran model {name}; not kept: it failed on the same inputs");
        }
        Ok(())
    }
}

pub(super) fn cases() -> Result {
    let temp = tempfile::tempdir()?;
    let records = temp.path().join("records");
    let source = temp.path().join("model.tla");
    let book = |forced| Book::at(&records, forced, false);
    let write = |text: &str| fs::write(&source, text);
    let inputs = || digest(std::slice::from_ref(&source), "bounds");
    let went = |forced, reuse, passes: bool| -> Result<(bool, bool)> {
        let mut ran = false;
        let done = book(forced).check("a/b", reuse, inputs, || {
            ran = true;
            passes
                .then_some(())
                .ok_or_else(|| "found a violation".into())
        });
        Ok((ran, done.is_ok()))
    };
    let (ran, reused) = ((true, true), (false, true));

    write("one")?;
    assert_eq!(went(false, true, true)?, ran);
    assert_eq!(went(false, true, true)?, reused);
    assert_eq!(went(false, false, true)?, ran, "without reuse");
    assert_eq!(went(true, true, true)?, ran, "forced");
    let settings = digest(std::slice::from_ref(&source), "wider bounds")?;
    assert!(!book(false).stands("a/b", &settings)?);
    assert!(book(false).stands("a/b", &inputs()?)?);
    book(false).change("a/b", |record| {
        record["passed"]["at"] = (now() - KEPT_SECONDS).into();
    })?;
    assert_eq!(went(false, true, true)?, ran, "a day old");

    let seen = book(true).check("a/b", true, inputs, || {
        assert!(!book(false).stands("a/b", &inputs()?)?);
        Ok(())
    });
    assert!(seen.is_ok(), "a rerun first drops the kept pass");
    write("two")?;
    assert_eq!(went(false, true, false)?, (true, false));
    assert_eq!(went(false, true, true)?, ran);
    assert_eq!(went(false, true, true)?, ran, "a rerun is not a kept pass");
    write("three")?;
    assert_eq!(went(false, true, true)?, ran);
    assert_eq!(went(false, true, true)?, reused);
    write("two")?;
    assert_eq!(went(false, true, true)?, ran);
    assert_eq!(went(false, true, true)?, ran, "the failure is remembered");

    let hosted = Book::at(&records, false, true);
    let run = |passes: bool| {
        hosted.check("a/b", true, inputs, || {
            passes
                .then_some(())
                .ok_or_else(|| "found a violation".into())
        })
    };
    write("hosted")?;
    run(true)?;
    assert_eq!(went(false, true, true)?, ran, "a hosted pass is not kept");
    assert_eq!(went(false, true, true)?, reused);
    assert!(!hosted.stands("a/b", &inputs()?)?, "hosted reads no pass");
    let seen = hosted.check("a/b", true, inputs, || {
        assert!(!book(false).stands("a/b", &inputs()?)?);
        Ok(())
    });
    assert!(seen.is_ok(), "a hosted run first drops the kept pass");
    assert_eq!(went(false, true, true)?, ran);
    assert!(run(false).is_err());
    assert_eq!(went(false, true, true)?, ran, "a hosted failure counts");

    write("damaged")?;
    for text in ["cut off", "[]", "3", "{}"] {
        assert_eq!(went(false, true, true)?, ran, "{text}");
        assert_eq!(went(false, true, true)?, reused, "{text}");
        fs::write(records.join("a-b.json"), text)?;
    }
    assert_eq!(went(false, true, true)?, ran, "a damaged record");

    write("four")?;
    book(false).check("a/b", true, inputs, || Ok(write("five")?))?;
    assert_eq!(went(false, true, true)?, ran, "inputs changed in the run");
    std::thread::scope(|scope| {
        for at in 0..8 {
            let book = book(false);
            scope.spawn(move || book.failed("many", &[&at.to_string()]).unwrap());
        }
    });
    let all = book(false).change("many", |record| record["failed"].as_object().unwrap().len())?;
    assert_eq!(all, 8, "no writer loses another's failure");
    *COUNTS.lock().unwrap() = Counts {
        ran: 0,
        reused: 0,
        doubted: 0,
    };
    for entry in fs::read_dir(".github/workflows")? {
        let text = fs::read_to_string(entry?.path())?;
        for local in ["cargo xtask verify", "cargo xtask suites"] {
            assert!(!text.contains(local), "A hosted job starts {local}");
        }
    }
    Ok(())
}
