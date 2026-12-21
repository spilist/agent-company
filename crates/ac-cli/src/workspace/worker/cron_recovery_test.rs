use super::*;
use std::{
    os::unix::process::CommandExt,
    process::{Command, Stdio},
};

#[test]
fn subprocess_helper() {
    let Ok(mode) = std::env::var("AC_CRON_RECOVERY_TEST") else {
        return;
    };
    let root = std::path::PathBuf::from(std::env::var_os("AC_CRON_TEST_ROOT").unwrap());
    if mode == "start" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        let ready = ["a".to_owned(), "b".to_owned()];
        starting(tree, claim["token"].as_str().unwrap(), &owner, &ready).unwrap();
        let child = Command::new("sleep")
            .arg("3")
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        spawned(tree, child.id()).unwrap();
        std::process::exit(0);
    }
    if mode == "own-edit" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(tree, token, &owner, &[]).unwrap();
        spawned(tree, i32::MAX as u32).unwrap();
        fs::write(tree.join("left-by-the-turn"), "edit").unwrap();
        let Disposition::Kept(reason) = settle(token).unwrap() else {
            panic!("a slot with the turn's own edit was reported released");
        };
        assert!(reason.contains("left-by-the-turn"), "{reason}");
        let listed = slots::list().unwrap();
        assert!(
            listed["slots"][0]["owner"]
                .as_str()
                .unwrap()
                .starts_with("cron2-")
        );
        fs::remove_file(tree.join("left-by-the-turn")).unwrap();
        assert_eq!(settle(token).unwrap(), Disposition::Released);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        return;
    }
    if mode == "live-group" {
        let _guard = lock().unwrap();
        let both = ["a".to_owned(), "b".to_owned()];
        let covering = |ready: &[String]| {
            let mut found = recover().unwrap();
            found.count_pending_charging_each_taken_task_to_the_oldest_wake(ready);
            found
        };
        let recovered = covering(&both);
        assert_eq!(
            (recovered.live, recovered.pending, recovered.held.len()),
            (1, 1, 0)
        );
        let taken = covering(&both[..1]);
        assert_eq!((taken.live, taken.pending), (1, 0));
        let more = ["a".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(covering(&more).pending, 1);
        let marker = marker(Path::new(
            slots::list().unwrap()["slots"][0]["tree"].as_str().unwrap(),
        ))
        .unwrap();
        let hour = std::time::Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&marker)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - hour)
            .unwrap();
        let old = covering(&both);
        assert_eq!(
            (old.live, old.pending),
            (1, 0),
            "an old marker is live, not starting"
        );
        fs::File::options()
            .write(true)
            .open(&marker)
            .unwrap()
            .set_modified(std::time::SystemTime::now())
            .unwrap();
        assert!(
            slots::list().unwrap()["slots"][0]["owner"]
                .as_str()
                .unwrap()
                .starts_with("cron2-")
        );
        return;
    }
    if mode == "orphan" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let token = claim["token"].as_str().unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        let mut orphan = Command::new("sleep")
            .arg("30")
            .current_dir(tree)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let older =
            start_ticks(&fs::read_to_string(format!("/proc/{}/stat", orphan.id())).unwrap())
                .unwrap();
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        fs::write(
            marker(tree).unwrap(),
            json!({"token":token,"owner":owner,"boot":boot.trim(),"start":older + 1,"phase":"starting","ready":["a"]})
                .to_string(),
        )
        .unwrap();
        spawned(tree, i32::MAX as u32).unwrap();
        let found = recover().unwrap();
        assert_eq!(
            (
                found.live,
                found.unrelated.len(),
                found.held.len(),
                found.released.len()
            ),
            (0, 1, 0, 0),
            "an orphan older than the dead member is listed, not live"
        );
        let mut again = recover().unwrap();
        again.count_pending_charging_each_taken_task_to_the_oldest_wake(&["a".to_owned()]);
        assert_eq!(again.pending, 0, "an orphan's slot charges no pending wake");
        assert!(
            slots::list().unwrap()["slots"][0]["owner"]
                .as_str()
                .unwrap()
                .starts_with("cron2-"),
            "the orphan's slot stays held"
        );
        assert!(
            orphan.try_wait().unwrap().is_none(),
            "the orphan was killed"
        );
        orphan.kill().unwrap();
        orphan.wait().unwrap();
        assert_eq!(recover().unwrap().released.len(), 1);
        return;
    }
    if mode == "dirty" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        starting(tree, claim["token"].as_str().unwrap(), &owner, &[]).unwrap();
        spawned(tree, i32::MAX as u32).unwrap();
        fs::write(tree.join("uncommitted"), "keep me").unwrap();
        let held = recover().unwrap().held;
        assert_eq!(held.len(), 1, "{held:?}");
        assert!(held[0]["reason"].as_str().unwrap().contains("uncommitted"));
        assert!(tree.join("uncommitted").exists());
        fs::remove_file(tree.join("uncommitted")).unwrap();
        assert_eq!(recover().unwrap().released.len(), 1);
        return;
    }
    if mode == "starting" || mode == "unmarked" {
        let _guard = lock().unwrap();
        let owner = owner(ac_agents::worker::TURNS[0].0).unwrap();
        let claim = slots::claim(&root.join("repo"), &owner, "HEAD").unwrap();
        let tree = Path::new(claim["tree"].as_str().unwrap());
        if mode == "starting" {
            starting(tree, claim["token"].as_str().unwrap(), &owner, &[]).unwrap();
        }
        assert_eq!(recover().unwrap().released.len(), 1);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
        return;
    }
    if mode == "recover" {
        let _guard = lock().unwrap();
        assert_eq!(recover().unwrap().released.len(), 1);
        assert!(slots::list().unwrap()["slots"][0]["owner"].is_null());
    }
}

#[test]
fn a_busy_cron_lock_is_reported_after_a_bounded_wait() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "workspace::worker::cron_recovery::tests::busy_helper",
            "--nocapture",
        ])
        .env("AC_CRON_BUSY_TEST", "1")
        .env("AC_SLOTS", dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn busy_helper() {
    if std::env::var_os("AC_CRON_BUSY_TEST").is_none() {
        return;
    }
    let held = lock().unwrap();
    let began = std::time::Instant::now();
    let error = lock_within(std::time::Duration::from_millis(300)).unwrap_err();
    assert!(error.is::<LockBusy>(), "{error}");
    assert!(began.elapsed() >= std::time::Duration::from_millis(300));
    drop(held);
    lock_within(std::time::Duration::from_millis(300)).unwrap();
}

#[test]
fn a_dead_member_with_an_older_orphan_holder_leaves_the_slot_held_but_not_live() {
    let (_dir, helper) = fixture();
    let out = helper("orphan");
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_surviving_child_keeps_the_slot_until_it_exits_and_a_turns_own_edit_keeps_it_held() {
    exercise("start", "live-group");
}

fn fixture() -> (tempfile::TempDir, impl Fn(&str) -> std::process::Output) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let repo = root.join("repo");
    fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=fixture",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ][..],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let run = move |mode: &str| {
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "workspace::worker::cron_recovery::tests::subprocess_helper",
                "--nocapture",
            ])
            .env("AC_CRON_RECOVERY_TEST", mode)
            .env("AC_CRON_TEST_ROOT", &root)
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_SLOT_COUNT", "1")
            .output()
            .unwrap()
    };
    (dir, run)
}

fn exercise(start_mode: &str, active_mode: &str) {
    let (_dir, helper) = fixture();
    let start = helper(start_mode);
    assert!(
        start.status.success(),
        "{}",
        String::from_utf8_lossy(&start.stderr)
    );
    let busy = helper(active_mode);
    assert!(
        busy.status.success(),
        "{}",
        String::from_utf8_lossy(&busy.stderr)
    );
    std::thread::sleep(std::time::Duration::from_secs(4));
    let recovered = helper("recover");
    assert!(
        recovered.status.success(),
        "{}{}",
        String::from_utf8_lossy(&recovered.stdout),
        String::from_utf8_lossy(&recovered.stderr)
    );
    let dirty = helper("dirty");
    assert!(
        dirty.status.success(),
        "{}{}",
        String::from_utf8_lossy(&dirty.stdout),
        String::from_utf8_lossy(&dirty.stderr)
    );
    for mode in ["own-edit", "starting", "unmarked"] {
        let result = helper(mode);
        assert!(
            result.status.success(),
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn only_an_older_process_outside_the_turn_is_called_unrelated() {
    let pid = std::process::id();
    let ticks = start_ticks(&fs::read_to_string("/proc/self/stat").unwrap()).unwrap();
    assert!(unrelated(false, Some((pid, ticks)), ticks).is_none());
    assert!(unrelated(true, Some((pid, ticks)), ticks + 1).is_none());
    assert!(unrelated(false, None, ticks + 1).is_none());
    let text = unrelated(false, Some((pid, ticks)), ticks + 1).unwrap();
    assert!(text.starts_with(&format!("pid {pid} (")), "{text}");
    assert!(!text.contains("unknown"), "{text}");
}

#[test]
fn a_task_taken_clears_only_the_wake_that_listed_it_first() {
    let ids = |names: &[&str]| names.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let recovery = |starting: Vec<(u64, Vec<String>)>| Recovery {
        released: Vec::new(),
        held: Vec::new(),
        unrelated: Vec::new(),
        live: starting.len(),
        pending: 0,
        starting,
    };
    let mut two = recovery(vec![(2, ids(&["a", "b"])), (1, ids(&["a", "b"]))]);
    two.count_pending_charging_each_taken_task_to_the_oldest_wake(&ids(&["a", "b"]));
    assert_eq!(two.pending, 2);
    two.count_pending_charging_each_taken_task_to_the_oldest_wake(&ids(&["b"]));
    assert_eq!(
        two.pending, 1,
        "one take clears one wake, the other still waits for b"
    );
    two.count_pending_charging_each_taken_task_to_the_oldest_wake(&[]);
    assert_eq!(two.pending, 0);
    let mut apart = recovery(vec![(1, ids(&["a"])), (2, ids(&["b"]))]);
    apart.count_pending_charging_each_taken_task_to_the_oldest_wake(&ids(&["b"]));
    assert_eq!(
        apart.pending, 1,
        "a take of a leaves the wake for b waiting"
    );
}
