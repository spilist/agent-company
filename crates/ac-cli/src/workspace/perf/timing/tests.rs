use std::{fs, path::Path, process::Command};

fn readers(journal: &Path) -> usize {
    let pid = std::process::id();
    if cfg!(target_os = "linux") {
        fs::read_dir(format!("/proc/{pid}/fd")).map_or(0, |dir| {
            dir.flatten()
                .filter(|fd| fs::read_link(fd.path()).is_ok_and(|path| path == journal))
                .count()
        })
    } else {
        let journal = fs::canonicalize(journal).unwrap_or_else(|_| journal.to_path_buf());
        Command::new("/usr/sbin/lsof")
            .args(["-p", &pid.to_string(), "-Fn"])
            .output()
            .map_or(0, |out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .filter(|line| {
                        line.strip_prefix('n').is_some_and(|path| {
                            let path = Path::new(path);
                            path == journal
                                || fs::canonicalize(path).is_ok_and(|path| path == journal)
                        })
                    })
                    .count()
            })
    }
}

#[test]
fn journal_wait_belongs_to_open() -> super::Result<()> {
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir()?;
    if std::env::var_os("AC_OPEN_TIMING_CHILD").is_none() {
        let mapping = dir.path().join("repositories.json");
        fs::write(&mapping, "{}")?;
        let name = concat!(module_path!(), "::journal_wait_belongs_to_open");
        let child = Command::new(std::env::current_exe()?)
            .args(["--exact", name.split_once("::").unwrap().1])
            .env("AC_OPEN_TIMING_CHILD", "1")
            .env("AC_REPOSITORIES", mapping)
            .output()?;
        assert!(child.status.success(), "{child:?}");
        assert!(
            String::from_utf8_lossy(&child.stdout).contains("1 passed"),
            "{child:?}"
        );
        return Ok(());
    }
    super::store::initialize(dir.path())?;
    let journal = dir.path().join("journal.sqlite3");
    let db = rusqlite::Connection::open(&journal)?;
    db.execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE")?;
    let before = readers(&journal);
    let hold = std::thread::spawn(move || {
        let start = Instant::now();
        while readers(&journal) <= before {
            assert!(start.elapsed() < Duration::from_secs(4));
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(300));
        drop(db);
    });
    let result = super::snapshot(dir.path());
    hold.join().unwrap();
    let (_, build) = result?;
    let open = super::Phase::Open;
    assert!(build.wall_us[&open] > build.thread_cpu_us[&open].unwrap() + 275_000);
    Ok(())
}

#[test]
fn noisy_installs() -> super::Result<()> {
    use super::super::{append, read_rows, series_file};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current"))?;
    let single = tempfile::tempdir()?;
    fs::create_dir_all(single.path().join("runtime/current"))?;
    let samples = [
        2111, 2618, 2778, 4161, 3706, 3567, 3147, 3210, 4163, 2867, 4567, 4366,
    ];
    for (index, ms) in samples.into_iter().enumerate() {
        let rev = match index {
            4 | 7 | 11 => index - 1,
            _ => index,
        }
        .to_string();
        fs::write(single.path().join("runtime/current/revision"), &rev)?;
        append(single.path(), &rev, f64::from(ms), Some("origin"))?;
        if index == 10 {
            let old = read_rows(&series_file(single.path()))?;
            let state = serde_json::to_value(&old.last().unwrap().state)?;
            assert_eq!(state["pending"].as_array().unwrap().len(), 1);
        }
        fs::write(root.join("runtime/current/revision"), &rev)?;
        let mut reads = [ms, 2800, ms, 2700, 2900].into_iter().enumerate();
        let chosen = super::median(|| {
            let (id, value) = reads.next().unwrap();
            Ok((f64::from(value), id))
        })?;
        if index >= 10 {
            assert_eq!(chosen, (2900.0, (f64::from(ms), 4)));
        }
        append(root, &rev, chosen.0, Some("origin"))?;
        let rows = read_rows(&series_file(root))?;
        let state = serde_json::to_value(&rows.last().unwrap().state)?;
        assert!(state["active"].is_null() && state["pending"].as_array().unwrap().is_empty());
    }
    Ok(())
}

#[test]
fn incomplete_batch_fails_even_with_three_successes() {
    for failure in [1, 5] {
        let mut count = 0;
        let result = super::median(|| {
            count += 1;
            if count == failure {
                return Err("snapshot unavailable".into());
            }
            Ok((100.0, ()))
        });
        assert_eq!(result.unwrap_err().to_string(), "snapshot unavailable");
        assert_eq!(count, failure);
    }
}
