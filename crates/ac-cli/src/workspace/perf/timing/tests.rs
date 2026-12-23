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
fn two_delayed_reads_cannot_dominate_the_sample() {
    let mut reads = [2111, 9000, 2700, 9000, 2900].into_iter().enumerate();
    let chosen = super::median(|| {
        let (id, ms) = reads.next().unwrap();
        Ok((f64::from(ms), id))
    });
    assert_eq!(chosen.unwrap(), (2900.0, 4));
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
