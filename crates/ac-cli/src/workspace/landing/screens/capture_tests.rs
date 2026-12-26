use super::*;

const MERGE: &str = "3333333333333333333333333333333333333333";

fn pair() -> Pair<'static> {
    Pair {
        base: "1111111111111111111111111111111111111111",
        head: "2222222222222222222222222222222222222222",
        merge: MERGE,
        tree: "4444444444444444444444444444444444444444",
    }
}

#[test]
fn two_callers_share_one_remaining_place() {
    let root = tempfile::tempdir().unwrap();
    let parent = root.path();
    let missing = "a".repeat(40);
    fs::create_dir(parent.join(&missing)).unwrap();
    assert!(admit(parent, &missing).is_err());
    fs::write(parent.join("notes"), "").unwrap();
    let first = admit(parent, "one").unwrap();
    fs::write(first.path().join("screens.json"), "{}").unwrap();
    let _second = admit(parent, "two").unwrap();
    let barrier = std::sync::Barrier::new(2);
    let attempt = || {
        barrier.wait();
        admit(parent, "next").map_err(|e| e.to_string())
    };
    let (a, b) = std::thread::scope(|scope| {
        let other = scope.spawn(attempt);
        (attempt(), other.join().unwrap())
    });
    let (Ok(last), Err(reason)) = (if a.is_ok() { (a, b) } else { (b, a) }) else {
        panic!("exactly one caller must get the last place");
    };
    assert!(reason.contains(&missing) && reason.contains("one.") && reason.contains("two."));
    assert_eq!(fs::read_dir(parent).unwrap().count(), 5);
    last.close().unwrap();
    admit(parent, "resumed").unwrap();
}

#[test]
fn unavailable_publication_waits_for_the_merge_capture_owner() {
    let root = tempfile::tempdir().unwrap();
    let expected = super::super::fixture(root.path(), &pair(), false).unwrap();
    let held = super::super::lock(root.path(), &pair()).unwrap();
    let second = fs::File::open(root.path().join("ac-screen-locks").join(MERGE)).unwrap();
    assert!(second.try_lock_shared().is_err());
    let path = root.path().to_owned();
    let (tx, rx) = std::sync::mpsc::channel();
    let caller = std::thread::spawn(move || {
        let kept = super::super::unavailable_for(&path, &pair(), "browser unavailable");
        tx.send(kept.map_err(|error| error.to_string())).unwrap();
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(50))
            .is_err()
    );
    drop(held);
    let preserved = rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap()
        .unwrap();
    caller.join().unwrap();
    assert_eq!(preserved, expected);
}

#[cfg(unix)]
#[test]
fn a_setup_error_keeps_host_paths_in_the_local_log() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let repo = root.path();
    let work = repo.join(".git/ac-screen-work");
    fs::create_dir_all(&work).unwrap();
    fs::set_permissions(&work, fs::Permissions::from_mode(0o500)).unwrap();
    let Err(CaptureFailure::Unavailable(reason)) = compare(repo, &pair(), true) else {
        panic!("an unwritable work directory leaves capture unavailable");
    };
    fs::set_permissions(&work, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!reason.contains(repo.to_str().unwrap()), "{reason}");
    let detail = crate::audit_tests::kept_text(&reason);
    assert!(detail.contains(work.to_str().unwrap()), "{detail}");
}

#[test]
fn a_full_set_of_comparisons_writes_no_lasting_record() {
    let root = tempfile::tempdir().unwrap();
    let captures = root.path().join(".git/ac-screens");
    for name in ["a", "b", "c", "d"] {
        fs::create_dir_all(captures.join(name)).unwrap();
    }
    assert!(matches!(
        compare(root.path(), &pair(), true),
        Err(CaptureFailure::Busy(_))
    ));
}

#[test]
fn an_existing_comparison_is_refused_rather_than_reported_as_captured() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join(".git/ac-screens").join(MERGE)).unwrap();
    let Err(CaptureFailure::Busy(reason)) = compare(root.path(), &pair(), false) else {
        panic!("existing evidence must be inspected, not reported as a new capture");
    };
    assert!(reason.contains(MERGE) && !reason.contains(root.path().to_str().unwrap()));
}
