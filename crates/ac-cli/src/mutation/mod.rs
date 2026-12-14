mod daily;
mod items;
mod report;
mod review;

use items::Item;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{Read, Seek, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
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

fn verdict(ok: bool, text: &str) -> &'static str {
    if ok {
        if text.lines().any(|l| {
            l.strip_prefix("test result: ok. ")
                .and_then(|s| s.split_whitespace().next())
                .and_then(|n| n.parse::<usize>().ok())
                .is_some_and(|n| n > 0)
        }) {
            "passed"
        } else {
            "error:no-test-ran"
        }
    } else if text.contains("error: test failed") {
        "FAILED"
    } else {
        "error:build"
    }
}

fn run_test(test: &str, timeout: u64) -> Result<&'static str> {
    let mut log = tempfile::tempfile()?;
    let mut child = Command::new("cargo")
        .args([
            "test", "--locked", "-p", "ac-cli", "--lib", test, "--", "--exact",
        ])
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?)
        .process_group(0)
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            log.rewind()?;
            let mut text = String::new();
            log.read_to_string(&mut text)?;
            return Ok(verdict(status.success(), &text));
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

fn with_mutant<T>(item: &Item, test: impl FnOnce() -> Result<T>) -> Result<T> {
    let path = Path::new(&item.rule.file);
    let original = fs::read_to_string(path)?;
    let mut changed = original.clone();
    changed.replace_range(item.start..item.end, &item.mutated);
    atomic(path, changed.as_bytes())?;
    let result = test();
    atomic(path, original.as_bytes())?;
    result
}

fn audit(items: &[Item]) -> Result<bool> {
    let list = String::from_utf8(output(
        Command::new("cargo").args(["test", "--locked", "-p", "ac-cli", "--lib", "--", "--list"]),
    )?)?;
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
        for item in items
            .iter()
            .filter(|i| i.rule.spec == spec && rules.contains(&i.rule.rule.as_str()))
        {
            let (candidate, compare) = with_mutant(item, || {
                Ok((run_test(test, 120)?, run_test(&item.rule.test, 120)?))
            })?;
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

const USAGE: &str = "ac mutation daily OUTPUT [--publish] [--ac PATH] | review [--advance REASON [--to COMMIT]] [--registry PATH] | list | audit | run [--report PATH] [--observe PATH] [--registry PATH] [--only RULE] [--limit N] [--timeout SECONDS] [--check-clean]";

pub fn run(args: &[String]) -> Result<bool> {
    let mut iter = args.iter().map(String::as_str);
    let Some(action) = iter.next() else {
        return Err(USAGE.into());
    };
    match action {
        "daily" => return daily::run(&args[1..]),
        "--help" | "-h" => {
            println!(
                "{USAGE}\nUse daily for a disposable slot. Run and audit temporarily modify generated Rust in a clean checkout."
            );
            return Ok(true);
        }
        "run" | "list" | "audit" | "review" => (),
        _ => return Err(USAGE.into()),
    }
    let (mut only, mut limit, mut timeout) = (None, None, 120);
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
        return audit(&items);
    }
    let registry = std::path::absolute(registry)?;
    let data: Value = serde_json::from_slice(&fs::read(&registry)?)?;
    let started = today()?;
    let mut results = vec![];
    let mut errors = vec![];
    let mut survivors = vec![];
    let mut killed = 0;
    for item in &items {
        if item.kind == "span-error" {
            eprintln!("{}", item.mutated);
            continue;
        }
        let outcome = with_mutant(item, || {
            run_test(&item.rule.test, timeout).or_else(|e| {
                eprintln!("{e}");
                Ok("error:runner")
            })
        })?;
        let row = json!({"name":item.name,"result":outcome});
        match outcome {
            "passed" => survivors.push(item.name.clone()),
            "FAILED" => killed += 1,
            _ => errors.push(row.clone()),
        }
        results.push(row);
        println!("{}: {outcome}", item.name);
    }
    let residue = status(&files)?;
    if !residue.is_empty() {
        errors.push(
            json!({"name":"tree:generated-residue","result":"error:residue","detail":residue}),
        )
    }
    let rev = String::from_utf8(output(Command::new("git").args(["rev-parse", "HEAD"]))?)?;
    let (reading, review, _) = review::review(Path::new("."), &data, "HEAD");
    let summary = json!({"version":1,"date":started,"commit":rev.trim(),"expected_count":items.len(),"attempted":results.len(),"mutants":results,"survivors":survivors,"errors":errors,"registry":registry,"test_review":review});
    println!(
        "summary: killed={killed} survived={} errors={} total={}",
        survivors.len(),
        errors.len(),
        results.len()
    );
    report::publish(report, observe, summary, &data, &survivors, reading)
}

#[cfg(test)]
mod tests;
