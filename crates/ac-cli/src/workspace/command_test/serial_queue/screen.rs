use super::helpers::{handoff_while_waiting, wait};
use super::{Workspace, run};
use serde_json::{Value, json};
use std::{fs, path::Path};

#[test]
fn automatic_browser_failure_reaches_approval_and_install() {
    super::exercise_queue(false, Some(2));
}

#[test]
fn automatic_first_browser_failure_reaches_approval_and_install() {
    super::exercise_queue(false, Some(1));
}

#[test]
fn automatic_build_failure_reaches_approval_and_install() {
    super::exercise_queue(false, Some(3));
}

pub(super) fn diagnostic(repo: &Path, reason: &str) -> String {
    let (_, id) = reason.split_once("local log ").expect(reason);
    assert!(id.starts_with("capture-") && !id.contains('/'));
    let path = repo.join(".git/ac-screen-logs").join(id);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    fs::read_to_string(path).unwrap()
}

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
    ci: impl FnMut(),
    capture_case: Option<u8>,
) {
    match capture_case {
        Some(1) => web_trial_failure(root, repo, merged, ci, false),
        Some(2) => web_trial_failure(root, repo, merged, ci, true),
        Some(3) => web_trial_build_failure(root, repo, merged, ci),
        None => web_trial_success(w, root, repo, head, merged, ci),
        Some(_) => unreachable!(),
    }
}

pub(super) fn web_trial_success(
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

pub(super) fn web_trial_failure(
    root: &Path,
    repo: &Path,
    merged: &str,
    ci: impl FnOnce(),
    later: bool,
) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    let unsent = || {
        assert!(!repo.join(".git/ac-landing-pending").exists());
        assert!(!root.join("sent").exists());
    };
    unsent();
    let captures = repo.join(".git/ac-screens");
    let before = fs::read_dir(&captures).map_or(0, |entries| entries.count());
    let (captures, held) = held_captures(repo);
    photos_and_link(root);
    run(
        repo,
        &["push", "origin", &format!("+{merged}:refs/pull/7/merge")],
    );
    let failure = if later {
        "partial-after-cleanup-failure"
    } else {
        "pause-driver"
    };
    fs::write(root.join(failure), "").unwrap();
    ci();
    let evidence = captures.join(merged).join("screens.json");
    wait(root, "unavailable screen record", || evidence.is_file());
    let saved: Value = serde_json::from_slice(&fs::read(&evidence).unwrap()).unwrap();
    assert_eq!(saved["merge"], merged);
    assert_eq!(saved["outcome"], "capture unavailable");
    let reason = saved["reason"].as_str().unwrap();
    assert!(reason.contains("Screen browser failed"), "{saved}");
    let reason = diagnostic(repo, reason);
    let expected = if later {
        "later browser unavailable"
    } else {
        "fixture browser unavailable"
    };
    assert!(reason.contains(expected), "{saved}");
    if !later {
        assert!(
            reason.contains("Cannot find module '@playwright/test'"),
            "{saved}"
        );
    }
    if later {
        assert!(root.join("failed-drivers").is_file());
        let retained = captures.join(merged).join("before");
        assert!(retained.join("level0-390x844-touch.png").is_file());
        assert!(retained.join("rules.json").is_file());
        assert!(!captures.join(merged).join("after").exists());
        restore_partial_cleanup(repo);
    } else {
        assert!(!captures.join(merged).join("before").exists());
        assert!(!captures.join(merged).join("after").exists());
    }
    unsent();
    assert!(!log().contains(&format!("Screen comparison for {merged} failed")));
    assert_eq!(
        fs::read_dir(&captures).unwrap().count(),
        before + held.len() + 1
    );
    for name in &held {
        assert_eq!(
            fs::read(captures.join(name).join("screens.json")).unwrap(),
            name.as_bytes()
        );
    }
    fs::remove_file(root.join(failure)).unwrap();
}

#[cfg(unix)]
fn restore_partial_cleanup(repo: &Path) {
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
fn restore_partial_cleanup(_repo: &Path) {}

pub(super) fn web_trial_build_failure(root: &Path, repo: &Path, merged: &str, ci: impl FnOnce()) {
    let log = || fs::read_to_string(root.join("server.stderr")).unwrap();
    let captures = repo.join(".git/ac-screens");
    let before = fs::read_dir(&captures).map_or(0, |entries| entries.count());
    let (captures, held) = held_captures(repo);
    photos_and_link(root);
    fs::remove_file(root.join("screen-ac")).unwrap();
    run(
        repo,
        &["push", "origin", &format!("+{merged}:refs/pull/7/merge")],
    );
    ci();
    let evidence = captures.join(merged).join("screens.json");
    wait(root, "build unavailable record", || evidence.is_file());
    let saved: Value = serde_json::from_slice(&fs::read(&evidence).unwrap()).unwrap();
    let reason = saved["reason"].as_str().unwrap();
    assert!(
        reason.contains("Screen build failed at cargo build"),
        "{saved}"
    );
    assert!(!saved.to_string().contains("fixture_private_123"));
    let detail = diagnostic(repo, reason);
    assert!(detail.contains("TOKEN=fixture_private_123"));
    assert!(detail.contains("fixture build unavailable: missing npm dependency"));
    assert!(!root.join("failed-drivers").exists());
    assert!(!root.join("sent").exists());
    assert!(!repo.join(".git/ac-landing-pending").exists());
    assert_eq!(
        fs::read_dir(&captures).unwrap().count(),
        before + held.len() + 1
    );
    assert!(!log().contains(&format!("Screen comparison for {merged} failed")));
}

pub(super) fn handoff(
    w: &mut Workspace,
    root: &Path,
    task: &str,
    report: &str,
    head: &str,
    prior: &str,
    failure: Option<bool>,
) {
    handoff_while_waiting(w, root, task, report, head, prior);
    let Some(failure) = failure else {
        return;
    };
    let view = w.show();
    assert!(!view.to_string().contains("fixture_private_123"));
    let row = view["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|goal| goal["work"].as_array().unwrap())
        .find(|work| work["task"] == task)
        .unwrap();
    assert!(
        row["standing"].as_str().unwrap().contains(if failure {
            "screen unavailable: Screen browser failed"
        } else {
            "screen unavailable: Screen build failed at cargo build"
        }),
        "{row}"
    );
    assert!(
        row["standing"]
            .as_str()
            .unwrap()
            .contains("environment unavailable), local log capture-"),
        "{row}"
    );
    assert!(!row.to_string().contains("missing npm dependency"));
    assert!(!row.to_string().contains("browser unavailable"));
    let main = w.show()["main_brief"]["main_session"]
        .as_str()
        .unwrap()
        .to_owned();
    let basis = &crate::conversation::thread(w, task)["basis"];
    let asked = w.apply(
        "accept-without-screen",
        &main,
        json!({"operation":"question","thread":task,"basis":basis,
            "body":"Install with the recorded screen failure?",
            "grounds":"Screen capture was unavailable because its environment failed; review passed.",
            "options":[format!("Install {head}"),"Hold"],"respondent":main,"affects":[],"supersedes":null}),
    );
    w.apply(
        "accept-without-screen-answer",
        &main,
        json!({"operation":"answer","question":"accept-without-screen","thread":task,
            "basis":asked["result"]["response_basis"],"body":format!("Install {head}")}),
    );
    wait(root, "approved unavailable check", || {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_checks WHERE report=?1
             AND json_extract(snapshot,'$.ready')=1
             AND json_extract(snapshot,'$.screens.outcome')='capture unavailable')",
            [report],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false)
    });
    let view = w.show();
    assert!(!view.to_string().contains("fixture_private_123"));
    let row = view["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|goal| goal["work"].as_array().unwrap())
        .find(|work| work["task"] == task)
        .unwrap();
    assert!(
        row["standing"]
            .as_str()
            .unwrap()
            .contains("environment unavailable), local log capture-"),
        "{row}"
    );
    assert!(!row.to_string().contains("missing npm dependency"));
    assert!(!row.to_string().contains("browser unavailable"));
}

pub(super) fn assert_record(path: &Path, merged: &str, failure: Option<bool>) {
    if failure.is_none() {
        let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(saved["screens"]["merge"], merged);
        assert_eq!(saved["screens"]["outcome"], "no visible change");
        assert_eq!(saved["screens"]["photos"].as_array().unwrap().len(), 12);
        return;
    }
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(!saved.to_string().contains("fixture_private_123"));
    let screens = &saved["screens"];
    assert_eq!(screens["merge"], merged);
    assert_eq!(screens["outcome"], "capture unavailable");
    let expected = if failure == Some(true) {
        "Screen browser failed (environment unavailable), local log capture-"
    } else {
        "Screen build failed at cargo build (environment unavailable), local log capture-"
    };
    assert!(screens["reason"].as_str().unwrap().contains(expected));
}

pub(super) fn assert_installed(store: &Path, installed: Option<&str>, failure: Option<bool>) {
    let (Some(installed), Some(failure)) = (installed, failure) else {
        return;
    };
    let expected = if failure {
        "Screen browser failed (environment unavailable), local log capture-"
    } else {
        "Screen build failed at cargo build (environment unavailable), local log capture-"
    };
    let db = rusqlite::Connection::open(store.join("journal.sqlite3")).unwrap();
    let mut installed_detail = db
        .prepare(
            "SELECT json_extract(request,'$.command.body') FROM workspace_requests
             WHERE json_extract(request,'$.command.operation')='comment'",
        )
        .unwrap();
    let details = installed_detail
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect::<Vec<_>>();
    assert!(
        details
            .iter()
            .all(|body| !body.contains("fixture_private_123"))
    );
    assert!(
        details.iter().any(|body| {
            body.contains("보고 ws-second-report의 독립 검토")
                && body.contains(&format!("Installed {installed}"))
                && body.contains("capture unavailable")
                && body.contains(expected)
        }),
        "installed screen failure reason missing for {installed}: {details:?}"
    );
}
