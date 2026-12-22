use super::*;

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
    let base = "1".repeat(40);
    let head = "2".repeat(40);
    let merge = "3".repeat(40);
    let tree = "4".repeat(40);
    let pair = super::super::Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    let expected = super::super::fixture(root.path(), &pair, false).unwrap();
    let held = super::super::lock(root.path(), &pair).unwrap();
    let path = root.path().to_owned();
    let (tx, rx) = std::sync::mpsc::channel();
    let caller = std::thread::spawn(move || {
        let base = "1".repeat(40);
        let head = "2".repeat(40);
        let merge = "3".repeat(40);
        let tree = "4".repeat(40);
        let pair = super::super::Pair {
            base: &base,
            head: &head,
            merge: &merge,
            tree: &tree,
        };
        tx.send(
            super::super::unavailable_for(&path, &pair, "browser unavailable")
                .map_err(|error| error.to_string()),
        )
        .unwrap();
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
fn failed_work_cleanup_stays_outside_published_evidence() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let git = root.path().join(".git");
    let captures = git.join("ac-screens");
    let work_parent = git.join("ac-screen-work");
    fs::create_dir_all(&captures).unwrap();
    fs::create_dir_all(&work_parent).unwrap();
    let work = tempfile::tempdir_in(&work_parent).unwrap();
    let locked = work.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("unfinished"), "still here").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    drop(work);
    assert!(locked.exists());

    let base = "1".repeat(40);
    let head = "2".repeat(40);
    let merge = "3".repeat(40);
    let tree = "4".repeat(40);
    let pair = super::super::Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    let out = admit(&captures, &merge).unwrap();
    let evidence = json!({
        "base":base,
        "head":head,
        "merge":merge,
        "tree":tree,
        "outcome":"capture unavailable",
        "reason":"browser unavailable",
    });
    fs::write(
        out.path().join("screens.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    fs::rename(out.path(), captures.join(&merge)).unwrap();
    assert_eq!(super::super::read(&git, &pair, true).unwrap(), evidence);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn unavailable_capture_does_not_accept_loss_of_its_retained_side() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (base, head, merge, tree) = (
        "1".repeat(40),
        "2".repeat(40),
        "3".repeat(40),
        "4".repeat(40),
    );
    let pair = super::super::Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    super::super::fixture(dir, &pair, false).unwrap();
    let root = dir.join("ac-screens").join(&merge);
    let unavailable = json!({
        "base":base,"head":head,"merge":merge,"tree":tree,
        "outcome":"capture unavailable","reason":"after browser failed",
        "retained":"before",
    });
    fs::write(root.join("screens.json"), unavailable.to_string()).unwrap();
    fs::remove_dir_all(root.join("after")).unwrap();
    fs::remove_dir_all(root.join("before")).unwrap();
    let error = super::super::read(dir, &pair, true)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Retained before photographs are missing"),
        "{error}"
    );
}

#[test]
fn unwritable_local_log_does_not_publish_the_diagnostic() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(".git"), "").unwrap();
    assert_eq!(
        failure(root.path(), "checkout", "TOKEN=fixture_private_123"),
        "checkout, local log unavailable"
    );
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
    let (base, merge) = ("1".repeat(40), "3".repeat(40));
    let pair = Pair {
        base: &base,
        head: &base,
        merge: &merge,
        tree: &base,
    };
    let Err(CaptureFailure::Unavailable(reason)) = compare(repo, &pair, true) else {
        panic!("an unwritable work directory leaves capture unavailable");
    };
    fs::set_permissions(&work, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!reason.contains(repo.to_str().unwrap()), "{reason}");
    let (_, id) = reason.split_once("local log ").expect(&reason);
    let detail = fs::read_to_string(repo.join(".git/ac-screen-logs").join(id)).unwrap();
    assert!(detail.contains(work.to_str().unwrap()), "{detail}");
}

#[test]
fn a_full_set_of_comparisons_writes_no_lasting_record() {
    let root = tempfile::tempdir().unwrap();
    let captures = root.path().join(".git/ac-screens");
    for name in ["a", "b", "c", "d"] {
        fs::create_dir_all(captures.join(name)).unwrap();
    }
    let (base, merge) = ("1".repeat(40), "3".repeat(40));
    let pair = Pair {
        base: &base,
        head: &base,
        merge: &merge,
        tree: &base,
    };
    assert!(matches!(
        compare(root.path(), &pair, true),
        Err(CaptureFailure::Busy(_))
    ));
}

#[test]
fn an_existing_comparison_is_refused_rather_than_reported_as_captured() {
    let root = tempfile::tempdir().unwrap();
    let (base, merge) = ("1".repeat(40), "3".repeat(40));
    fs::create_dir_all(root.path().join(".git/ac-screens").join(&merge)).unwrap();
    let pair = Pair {
        base: &base,
        head: &base,
        merge: &merge,
        tree: &base,
    };
    let Err(CaptureFailure::Busy(reason)) = compare(root.path(), &pair, false) else {
        panic!("existing evidence must be inspected, not reported as a new capture");
    };
    assert!(reason.contains(&merge) && !reason.contains(root.path().to_str().unwrap()));
}
