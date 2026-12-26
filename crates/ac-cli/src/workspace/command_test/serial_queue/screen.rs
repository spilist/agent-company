use super::helpers::{diagnostic, wait};
use super::{Workspace, run};
use serde_json::Value;
use std::{fs, path::Path};

fn held_captures(repo: &Path) -> (std::path::PathBuf, Vec<String>) {
    let captures = repo.join(".git/ac-screens");
    let held = [1, 2, 3, 4].map(|i| i.to_string().repeat(40));
    for name in &held {
        fs::create_dir_all(captures.join(name)).unwrap();
        fs::write(captures.join(name).join("screens.json"), name).unwrap();
    }
    (captures, held.into())
}

pub(super) fn photos_and_link(root: &Path) {
    let photos = root.join("photos");
    fs::create_dir_all(&photos).unwrap();
    for (size, w, h) in [("390x844-touch", 390, 844), ("1280x800", 1280, 800)] {
        let mut data = Vec::new();
        let mut encoder = png::Encoder::new(&mut data, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![0; (3 * w * h) as usize])
            .unwrap();
        for page in [
            "level0",
            "repository",
            "goal-board",
            "postit",
            "files",
            "links",
        ] {
            fs::write(photos.join(format!("{page}-{size}.png")), &data).unwrap();
        }
    }
    let link = root.join("screen-ac");
    if !link.exists() {
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), link).unwrap();
    }
}

pub(super) fn web_trial(
    w: &Workspace,
    root: &Path,
    repo: &Path,
    head: &str,
    merged: &str,
    mut ci: impl FnMut(),
) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    let unsent = || {
        assert!(!repo.join(".git/ac-landing-pending").exists());
        assert!(!root.join("sent").exists());
    };
    let missing = || {
        log()
            .matches(&format!("No Verify pull_request run found for {head}"))
            .count()
    };
    let fenced = || {
        rusqlite::Connection::open(w.store.join("journal.sqlite3"))
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task='ws-second-task')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap()
    };
    unsent();
    assert!(!repo.join(".git/ac-screens").exists());
    let main = run(repo, &["rev-parse", "main"]);
    let absent = missing();
    let (captures, held) = held_captures(repo);
    photos_and_link(root);
    fs::write(root.join("paused"), r#"{"workflow_runs":[]}"#).unwrap();
    fs::write(root.join("product-observation"), "").unwrap();
    fs::write(root.join("malformed-after"), "").unwrap();
    run(
        repo,
        &["push", "origin", &format!("+{merged}:refs/pull/7/merge")],
    );
    ci();
    let evidence = captures.join(merged).join("screens.json");
    let observed = |expected: &str| {
        let invalid = captures.join(format!("{merged}.invalid.json"));
        fs::read(invalid).ok().is_some_and(|bytes| {
            let marker: Value = serde_json::from_slice(&bytes).unwrap();
            let reason = marker["reason"].as_str().unwrap();
            reason.contains("candidate defect") && diagnostic(repo, reason).contains(expected)
        })
    };
    wait(root, "product screen observation", || {
        log().contains(&format!("Screen comparison for {merged} failed"))
            && observed("expected region missing")
    });
    assert!(!evidence.exists());
    assert!(!captures.join(merged).exists());
    unsent();
    assert!(!fenced());
    assert_eq!(run(repo, &["rev-parse", "main"]), main);
    let drivers = root.join("failed-drivers");
    fs::write(root.join("later-browser-failure"), "").unwrap();
    fs::remove_file(root.join("product-observation")).unwrap();
    wait(root, "capture again after the browser failure", || {
        captures.join(merged).exists()
            || fs::read_to_string(&drivers).is_ok_and(|runs| runs.lines().count() > 1)
    });
    assert!(!captures.join(merged).exists());
    assert!(observed("expected region missing"));
    unsent();
    assert!(!fenced());
    let failed = log()
        .matches(&format!("Screen comparison for {merged} failed"))
        .count();
    fs::remove_file(root.join("later-browser-failure")).unwrap();
    wait(root, "fatal malformed screen record", || {
        log()
            .matches(&format!("Screen comparison for {merged} failed"))
            .count()
            > failed
            && log().contains("Invalid captured photograph level0-1280x800.png")
    });
    assert!(!evidence.exists());
    assert!(!captures.join(merged).exists());
    unsent();
    assert!(!fenced());
    assert_eq!(run(repo, &["rev-parse", "main"]), main);
    fs::remove_file(&drivers).unwrap();
    fs::remove_file(root.join("malformed-after")).unwrap();
    let failed = log()
        .matches(&format!("Screen comparison for {merged} failed"))
        .count();
    fs::write(root.join("complete-without-measurements"), "").unwrap();
    wait(root, "completed output without measurements", || {
        log()
            .matches(&format!("Screen comparison for {merged} failed"))
            .count()
            > failed
            && observed("exited without measurements")
    });
    assert!(!evidence.exists());
    assert!(!captures.join(merged).exists());
    unsent();
    assert!(!fenced());
    assert_eq!(run(repo, &["rev-parse", "main"]), main);
    fs::remove_file(root.join("complete-without-measurements")).unwrap();
    fs::write(root.join("cleanup-failure"), "").unwrap();
    wait(root, "Verify changed during capture", || {
        !root.join("paused").exists()
    });
    wait(root, "stale Verify observed after capture", || {
        missing() > absent
    });
    unsent();
    assert!(!fenced());
    assert_eq!(run(repo, &["rev-parse", "main"]), main);
    ci();
    wait(root, "successful screen record", || evidence.is_file());
    unsent();
    let saved: Value = serde_json::from_slice(&fs::read(evidence).unwrap()).unwrap();
    assert_eq!(saved["merge"], merged);
    assert_eq!(saved["outcome"], "no visible change");
    assert_eq!(saved["photos"].as_array().unwrap().len(), 12);
    assert!(!log().contains("expected region missing"));
    assert!(!root.join("failed-drivers").exists());
    assert!(!log().contains("later browser unavailable"));
    assert_eq!(fs::read_dir(&captures).unwrap().count(), 5);
    for name in &held {
        assert_eq!(
            fs::read(captures.join(name).join("screens.json")).unwrap(),
            name.as_bytes()
        );
    }
}

#[cfg(unix)]
pub(super) fn restore_partial_cleanup(repo: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let root = repo.join(".git/ac-screen-work");
    let mut pending = vec![root];
    let mut directories = Vec::new();
    while let Some(path) = pending.pop() {
        let Ok(entries) = fs::read_dir(&path) else {
            continue;
        };
        directories.push(path);
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    for directory in directories.into_iter().rev() {
        let _ = fs::set_permissions(&directory, fs::Permissions::from_mode(0o700));
    }
}

#[cfg(not(unix))]
pub(super) fn restore_partial_cleanup(_repo: &Path) {}
