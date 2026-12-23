mod daily;
mod items;
mod report;
mod review;
mod switch;

use items::Item;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Seek, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::Command,
    sync::Mutex,
    time::{Duration, Instant},
};
use switch::Built;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{cmd:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(out.stdout)
}

fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    if let Ok(old) = fs::metadata(path) {
        temp.as_file().set_permissions(old.permissions())?
    }
    temp.persist(path)?;
    Ok(())
}

fn verdict(code: Option<i32>, active: bool, text: &str) -> &'static str {
    let ran = |result: &str| {
        let mut lines = text.lines();
        lines.any(|line| line.starts_with(&format!("test result: {result}")))
    };
    match code {
        Some(0) if ran("ok. 0 passed") => "error:no-test-ran",
        Some(0 | 101) if !active => "error:inactive",
        Some(0) if ran("ok. 1 passed; 0 failed") => "passed",
        Some(101) if ran("FAILED. 0 passed; 1 failed") => "FAILED",
        _ => "error:runner",
    }
}

fn run_test(
    built: &Built,
    test: &str,
    mutant: Option<usize>,
    timeout: u64,
) -> Result<&'static str> {
    let mut log = tempfile::tempfile()?;
    let mut cmd = Command::new(&built.binary);
    cmd.args([test, "--exact"])
        .current_dir(&built.dir)
        .env_remove("AC_MUTANT")
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?)
        .process_group(0);
    if let Some(id) = mutant {
        cmd.env("AC_MUTANT", id.to_string());
    }
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            log.rewind()?;
            let mut text = Vec::new();
            log.read_to_end(&mut text)?;
            let text = String::from_utf8_lossy(&text);
            let told = |id| text.contains(&format!("mutant {id} is active\n"));
            return Ok(verdict(status.code(), mutant.is_none_or(told), &text));
        }
        if start.elapsed() >= Duration::from_secs(timeout) {
            if let Some(pid) = rustix::process::Pid::from_raw(child.id() as i32) {
                let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
            }
            child.wait()?;
            return Ok("error:timeout");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn judge(built: &Built, items: &[Item], jobs: usize, timeout: u64) -> (Vec<Value>, Vec<Value>) {
    let judged = |test: &str, mutant| {
        run_test(built, test, mutant, timeout).unwrap_or_else(|error| {
            eprintln!("{error}");
            "error:runner"
        })
    };
    let tests: BTreeSet<_> = items.iter().map(|item| item.rule.test.as_str()).collect();
    let (broken, sound): (Vec<_>, Vec<_>) = tests
        .into_iter()
        .map(|test| (test, judged(test, None)))
        .partition(|(_, outcome)| *outcome != "passed");
    let sound: BTreeSet<_> = sound.into_iter().map(|(test, _)| test).collect();
    let errors = broken
        .into_iter()
        .map(|(test, outcome)| json!({"name":format!("unmutated:{test}"),"result":outcome}));
    let queue = Mutex::new(items.iter().enumerate());
    let rows = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| {
                loop {
                    let Some((id, item)) = queue.lock().unwrap().next() else {
                        return;
                    };
                    let outcome = if item.kind == "span-error" {
                        eprintln!("{}", item.mutated);
                        continue;
                    } else if built.invalid.contains_key(&id) {
                        "error:build"
                    } else if sound.contains(item.rule.test.as_str()) {
                        judged(&item.rule.test, Some(id))
                    } else {
                        continue;
                    };
                    println!("{}: {outcome}", item.name);
                    let mut row = json!({"name":item.name,"result":outcome});
                    if let Some(said) = built.invalid.get(&id) {
                        println!("{}: it does not compile: {said}", item.name);
                        row["reason"] = said.as_str().into();
                    }
                    rows.lock().unwrap().insert(id, row);
                }
            });
        }
    });
    (
        rows.into_inner().unwrap().into_values().collect(),
        errors.collect(),
    )
}

fn audit(items: &[Item], timeout: u64) -> Result<bool> {
    let built = switch::build(items)?;
    let list = String::from_utf8(output(Command::new(&built.binary).arg("--list"))?)?;
    let mut report = json!({"seat-act":{"solo_kills":0,"probes":0},"schedule-emitted":{"solo_kills":0,"probes":0}});
    for (key, func, spec, rules) in [
        (
            "issues-check",
            "draft_facts_rejects_duplicate_acceptance_and_wrong_column",
            "issues",
            &["check"][..],
        ),
        (
            "landing-allowed",
            "sha_test_failure_retries_without_rerun_and_red_waits",
            "journal",
            &["rerun_allowed", "conflict_resume_allowed", "review_allowed"][..],
        ),
    ] {
        let test = list
            .lines()
            .filter_map(|l| l.strip_suffix(": test"))
            .find(|l| l.ends_with(&format!("::{func}")))
            .ok_or_else(|| format!("test fn not found: {func}"))?;
        let (mut probes, mut kills) = (0, 0);
        for (id, item) in items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.rule.spec == spec && rules.contains(&i.rule.rule.as_str()))
        {
            let candidate = match run_test(&built, test, Some(id), timeout)? {
                "error:inactive" => run_test(&built, test, None, timeout)?,
                outcome => outcome,
            };
            let compare = run_test(&built, &item.rule.test, Some(id), timeout)?;
            if candidate.starts_with("error") || compare.starts_with("error") {
                return Err(format!("{}: {candidate} {compare}", item.name).into());
            }
            probes += 1;
            kills += usize::from(candidate == "FAILED" && compare == "passed");
            println!("{} cand={candidate} compare={compare}", item.name);
        }
        report[key] = json!({"solo_kills":kills,"probes":probes});
    }
    let bytes = serde_json::to_vec_pretty(&report)?;
    atomic(Path::new("tools/mutation/audit-result.json"), &bytes)?;
    println!("{report}");
    Ok(true)
}

fn status(files: &BTreeSet<&str>) -> Result<String> {
    Ok(String::from_utf8(output(
        Command::new("git")
            .args(["status", "--porcelain", "--"])
            .args(files),
    )?)?)
}

fn today() -> Result<String> {
    Ok(rusqlite::Connection::open_in_memory()?.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%S+00:00','now')",
        [],
        |r| r.get(0),
    )?)
}

const USAGE: &str = "ac mutation daily OUTPUT [--publish] [--ac PATH] | review [--advance REASON [--to COMMIT]] [--registry PATH] | list | audit | run [--report PATH] [--observe PATH] [--registry PATH] [--only RULE] [--limit N] [--timeout SECONDS] [--jobs N] [--check-clean]";

pub fn run(args: &[String]) -> Result<bool> {
    let mut iter = args.iter().map(String::as_str);
    let Some(action) = iter.next() else {
        return Err(USAGE.into());
    };
    match action {
        "daily" => return daily::run(&args[1..]),
        "--help" | "-h" => {
            println!(
                "{USAGE}\nUse daily for a disposable slot. Run and audit temporarily add every mutant to the generated Rust in a clean checkout."
            );
            return Ok(true);
        }
        "run" | "list" | "audit" | "review" => (),
        _ => return Err(USAGE.into()),
    }
    let (mut only, mut limit, mut timeout) = (None, None, 120);
    let mut jobs = std::thread::available_parallelism()?.get() / 2;
    let mut registry = "tools/mutation/registry.json";
    let (mut report, mut observe, mut advance, mut to) = (None, None, None, None);
    while let Some(arg) = iter.next() {
        if arg == "--check-clean" {
            continue;
        }
        let value = iter.next().ok_or(USAGE)?;
        match arg {
            "--advance" | "--to" if action != "review" => return Err(USAGE.into()),
            "--advance" => advance = Some(value),
            "--to" => to = Some(value),
            "--only" => only = Some(value),
            "--limit" => limit = Some(value.parse()?),
            "--jobs" => jobs = value.parse()?,
            "--timeout" => timeout = value.parse()?,
            "--registry" => registry = value,
            "--observe" => observe = Some(Path::new(value)),
            "--report" => report = Some(Path::new(value)),
            _ => return Err(USAGE.into()),
        }
    }
    if action == "review" {
        let to = to.unwrap_or("HEAD");
        let data: Value = match advance {
            Some(reason) => {
                review::advance(Path::new("."), Path::new(registry), reason, to, &today()?)?
            }
            None => serde_json::from_slice(&fs::read(registry)?)?,
        };
        let (reading, detail, _) = review::review(Path::new("."), &data, to);
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"reading":reading,"review":detail}))?
        );
        // Unreviewed files are the expected daily state; only an unobserved range fails.
        return Ok(reading["level"] != "unknown");
    }
    let rules = items::enumerate()?;
    let mut items = items::build(&rules, only)?;
    if let Some(n) = limit {
        items.truncate(n)
    }
    if action == "list" {
        println!("{}", serde_json::to_string(&items)?);
        return Ok(true);
    }
    let files = rules.iter().map(|r| r.file.as_str()).collect();
    let dirty = status(&files)?;
    if !dirty.is_empty() {
        return Err(format!("refusing: generated files are not clean:\n{dirty}").into());
    }
    if action == "audit" {
        if only.is_some() || limit.is_some() || items.iter().any(|item| item.kind == "span-error") {
            return Err("audit requires complete enumeration".into());
        }
        return audit(&items, timeout);
    }
    let registry = std::path::absolute(registry)?;
    let mut data: Value = serde_json::from_slice(&fs::read(&registry)?)?;
    if only.is_some() || limit.is_some() {
        report::narrow(&mut data, &items);
    }
    let started = today()?;
    let built = switch::build(&items)?;
    let (results, mut errors) = judge(&built, &items, jobs, timeout);
    drop(built);
    let named = |outcome: &str| {
        let rows = results.iter().filter(|row| row["result"] == outcome);
        rows.filter_map(|row| row["name"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let (survivors, killed) = (named("passed"), named("FAILED").len());
    let failed = |row: &&Value| {
        !["passed", "FAILED", "error:build"].contains(&row["result"].as_str().unwrap_or(""))
    };
    errors.extend(results.iter().filter(failed).cloned());
    let invalid = results.iter().filter(|row| row["result"] == "error:build");
    let invalid: Vec<_> = invalid.cloned().collect();
    let residue = status(&files)?;
    if !residue.is_empty() {
        errors.push(
            json!({"name":"tree:generated-residue","result":"error:residue","detail":residue}),
        )
    }
    let rev = String::from_utf8(output(Command::new("git").args(["rev-parse", "HEAD"]))?)?;
    let (reading, review, _) = review::review(Path::new("."), &data, "HEAD");
    let summary = json!({"version":1,"date":started,"commit":rev.trim(),"expected_count":items.len(),"attempted":results.len(),"mutants":results,"survivors":survivors,"errors":errors,"invalid":invalid,"registry":registry,"test_review":review});
    println!(
        "summary: killed={killed} survived={} errors={} invalid={} judged {} of {} generated",
        survivors.len(),
        errors.len(),
        invalid.len(),
        results.len(),
        items.len()
    );
    for error in &errors {
        eprintln!("not judged: {} {}", error["name"], error["result"]);
    }
    report::publish(report, observe, summary, &data, &survivors, reading)
}

#[cfg(test)]
mod tests;
