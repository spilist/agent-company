use super::{Result, command, env};
#[cfg(target_os = "linux")]
use rustix::process::{Pid, Signal, WaitOptions, kill_process, set_child_subreaper, waitpid};
use std::{
    sync::Mutex,
    thread::{scope, sleep},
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

#[cfg(target_os = "linux")]
fn descendants() -> Result<Vec<Pid>> {
    let mut edges = Vec::new();
    for entry in std::fs::read_dir("/proc")? {
        let Ok(entry) = entry else { continue };
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let rest = stat.rsplit_once(") ").map_or("", |(_, rest)| rest);
        let mut fields = rest.split_whitespace();
        if fields.next().is_some_and(|s| s.starts_with(['Z', 'X'])) {
            continue;
        }
        if let Some(ppid) = fields.next().and_then(|v| v.parse::<i32>().ok()) {
            edges.push((pid, ppid));
        }
    }
    let mut tree = vec![std::process::id() as i32];
    let mut at = 0;
    while let Some(parent) = tree.get(at).copied() {
        tree.extend(edges.iter().filter(|(_, p)| *p == parent).map(|(p, _)| *p));
        at += 1;
    }
    Ok(tree.into_iter().skip(1).filter_map(Pid::from_raw).collect())
}

#[cfg(target_os = "linux")]
fn kill_all() -> Result {
    for _ in 0..1000 {
        let live = descendants()?;
        if live.is_empty() {
            return Ok(());
        }
        for pid in &live {
            let _ = kill_process(*pid, Signal::STOP);
        }
        for pid in &live {
            let _ = kill_process(*pid, Signal::KILL);
        }
        sleep(Duration::from_millis(10));
    }
    Err("child processes survived cancellation".into())
}

pub fn all(overlap: bool, work: Vec<Work>) -> Result {
    if !overlap || !cfg!(target_os = "linux") {
        return work.into_iter().try_for_each(first_failure);
    }
    #[cfg(target_os = "linux")]
    set_child_subreaper(Pid::from_raw(1))?;
    scope(|scope| {
        let steps: Vec<_> = work
            .into_iter()
            .map(|work| scope.spawn(move || first_failure(work)))
            .collect();
        while !steps.iter().all(|step| step.is_finished()) {
            if stopped() {
                #[cfg(target_os = "linux")]
                kill_all()?;
            }
            sleep(Duration::from_millis(20));
        }
        let ended: Vec<_> = steps.into_iter().map(|step| step.join().unwrap()).collect();
        if stopped() {
            #[cfg(target_os = "linux")]
            {
                kill_all()?;
                while let Ok(Some(_)) = waitpid(None, WaitOptions::NOHANG) {}
            }
        }
        ended.into_iter().try_for_each(|end| end)
    })
}

fn held(path: &std::path::Path) -> Result<bool> {
    let file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(path)?;
    Ok(file.try_lock().is_err())
}

pub fn spawner(path: &str) -> Result {
    let file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(path)?;
    file.lock()?;
    rustix::io::fcntl_setfd(&file, rustix::io::FdFlags::empty())?;
    loop {
        let _ = std::process::Command::new("sleep").arg("30").spawn();
        sleep(Duration::from_millis(10));
    }
}

pub fn fixture(path: &str) -> Result {
    let spawner = || {
        let exe = env::current_exe()?;
        super::run(command(exe.to_str().ok_or("Non-UTF-8 path")?).args(["overlap-spawn", path]))
    };
    let failing = || {
        let start = Instant::now();
        while !held(std::path::Path::new(path))? {
            if start.elapsed() > Duration::from_secs(3) {
                return Err("the child-spawning step never took the lock".into());
            }
            sleep(Duration::from_millis(10));
        }
        sleep(Duration::from_millis(100));
        Err("the first failure".into())
    };
    Err(all(true, vec![Box::new(spawner), Box::new(failing)]).unwrap_err())
}

pub fn cases() -> Result {
    if !cfg!(target_os = "linux") {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("overlap.lock");
    let text = path.to_str().ok_or("Invalid lock path")?;
    let start = Instant::now();
    let exe = env::current_exe()?;
    let ended = command(exe.to_str().ok_or("Non-UTF-8 path")?)
        .args(["overlap-probe", text])
        .output()?;
    let said = String::from_utf8(ended.stderr)?;
    assert!(!ended.status.success() && !held(&path)?, "{said}");
    assert!(start.elapsed() < Duration::from_secs(30), "{said}");
    assert!(
        said.contains("Stopping every other step: the first failure"),
        "{said}"
    );
    Ok(())
}
