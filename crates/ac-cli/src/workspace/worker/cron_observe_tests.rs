use super::*;
use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

const ROLE: &str = "AC_TEST_UNREADABLE";

/// The child of the test below: this test binary made unreadable to `/proc` readers, as
/// `gpg-agent` is.
#[test]
fn unreadable_process_fixture() {
    if std::env::var_os(ROLE).is_none() {
        return;
    }
    set_dumpable_behavior(DumpableBehavior::NotDumpable).unwrap();
    println!("unreadable");
    std::io::stdin().read_line(&mut String::new()).unwrap();
}

struct Unreadable(Child);

impl Unreadable {
    fn spawn() -> Self {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["unreadable_process_fixture", "--nocapture"])
            .env(ROLE, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap().ends_with("unreadable")));
        Self(child)
    }

    /// Looks at this child alone, so other processes of the machine decide nothing.
    fn busy(&self) -> Result<bool> {
        let process = PathBuf::from(format!("/proc/{}", self.0.id()));
        assert!(fs::read_link(process.join("cwd")).is_err());
        busy_among([Ok(process)].into_iter(), Path::new("/nonexistent"), 0)
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn only_a_process_that_may_descend_from_a_turn_is_unknown_when_unreadable() {
    // The bit belongs to a thread and passes to what that thread starts, as in `cron-supervise`.
    let descendant = std::thread::spawn(|| {
        rustix::thread::set_no_new_privs(true).unwrap();
        Unreadable::spawn()
    });
    assert!(descendant.join().unwrap().busy().is_err());
    let own = fs::read_to_string("/proc/self/status").unwrap();
    if outside_every_turn(&own) {
        assert!(!Unreadable::spawn().busy().unwrap());
    } else {
        eprintln!("not run: this test already has no_new_privs, which no child can clear");
    }
    for may_be_ours in ["NoNewPrivs:\t1\n", "Name:\tx\n", ""] {
        assert!(!outside_every_turn(may_be_ours));
    }
}
