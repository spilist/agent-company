use super::{Result, command, env, output};
use rustix::process::{Pid, Signal, kill_process};
use std::{
    sync::Mutex,
    thread::{ScopedJoinHandle, scope, sleep},
    time::{Duration, Instant},
};

static FAILED: Mutex<Option<String>> = Mutex::new(None);

pub type Work<'a> = Box<dyn FnOnce() -> Result + Send + 'a>;

pub fn stopped() -> bool {
    FAILED.lock().unwrap().is_some()
}

fn first_failure(work: Work) -> Result {
    work().map_err(|error| {
        let mut failed = FAILED.lock().unwrap();
        let first = failed.get_or_insert_with(|| {
            eprintln!("Stopping every other step: {error}");
            error.to_string()
        });
        first.clone().into()
    })
}

pub fn all(overlap: bool, work: Vec<Work>) -> Result {
    if !overlap {
        return work.into_iter().try_for_each(first_failure);
    }
    scope(|scope| {
        let start = |(place, work)| {
            scope.spawn(move || {
                #[cfg(target_os = "linux")]
                if place > 0 {
                    rustix::process::nice(5)?;
                }
                first_failure(work)
            })
        };
        let steps: Vec<_> = work.into_iter().enumerate().map(start).collect();
        while !steps.iter().all(ScopedJoinHandle::is_finished) {
            if stopped() {
                kill_children()?;
            }
            sleep(Duration::from_millis(50));
        }
        let mut ended = steps.into_iter().map(|step| step.join().unwrap());
        ended.try_for_each(|end| end)
    })
}

fn kill_children() -> Result {
    let _alone = FAILED.lock().unwrap();
    let listed = output(std::process::Command::new("ps").args(["-Ao", "pid=,ppid="]))?;
    let pair = |line: &str| {
        let (pid, parent) = line.trim().split_once(' ')?;
        Some((pid.parse().ok()?, parent.trim().parse().ok()?))
    };
    let known: Vec<(i32, i32)> = listed.lines().filter_map(pair).collect();
    let mut tree = vec![std::process::id() as i32];
    let mut at = 0;
    while let Some(parent) = tree.get(at).copied() {
        tree.extend(
            known
                .iter()
                .filter(|(_, of)| *of == parent)
                .map(|(pid, _)| pid),
        );
        at += 1;
    }
    for pid in tree.into_iter().skip(1).filter_map(Pid::from_raw) {
        let _ = kill_process(pid, Signal::KILL);
    }
    Ok(())
}

pub fn fixture() -> Result {
    let waiting = || super::run(command("timeout").args(["60", "sleep", "60"]));
    let inner = || all(true, vec![Box::new(waiting), Box::new(waiting)]);
    let failing = || {
        sleep(Duration::from_millis(300));
        Err("the first failure".into())
    };
    all(true, vec![Box::new(inner), Box::new(failing)])
}

pub fn cases() -> Result {
    let start = Instant::now();
    let ended = command(env::current_exe()?.to_str().ok_or("Non-UTF-8 path")?)
        .arg("overlap-probe")
        .output()?;
    let said = String::from_utf8(ended.stderr)?;
    assert!(!ended.status.success());
    assert!(start.elapsed() < Duration::from_secs(30), "{said}");
    assert!(
        said.starts_with("Stopping every other step: the first failure\n"),
        "{said}"
    );
    assert!(said.ends_with("Error: \"the first failure\"\n"), "{said}");
    Ok(())
}
