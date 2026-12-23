use super::*;
use std::os::unix::fs::PermissionsExt;

fn digest(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                found.push((
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    Sha256::digest(std::fs::read(&path).unwrap())
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect(),
                ));
            }
        }
    }
    found.sort();
    found
}

fn look(store: &Path, out: Option<&Path>) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command.args(["workspace", "look"]).arg(store);
    if let Some(out) = out {
        command.arg(out);
    }
    command.output().unwrap()
}

#[test]
fn look_refuses_a_store_without_an_installed_build_and_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("journal.sqlite3"), "journal").unwrap();
    let before = digest(&store);
    let done = look(&store, None);
    assert!(
        !done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stdout)
    );
    assert!(
        String::from_utf8_lossy(&done.stderr).contains("runtime/current"),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert_eq!(digest(&store), before);
}

#[test]
fn look_refuses_a_capture_folder_inside_the_store() {
    let directory = tempfile::tempdir().unwrap();
    let store = directory.path().join("store");
    let current = store.join("runtime/current");
    std::fs::create_dir_all(current.join("workspace")).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), current.join("ac")).unwrap();
    std::fs::write(current.join("workspace/index.html"), "page").unwrap();
    let before = digest(&store);
    let done = look(&store, Some(&store.join("captured-here")));
    assert!(
        !done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stdout)
    );
    assert!(
        String::from_utf8_lossy(&done.stderr).contains("inside the store"),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert_eq!(digest(&store), before);
    assert!(!store.join("captured-here").exists());
    let alias = directory.path().join("store-alias");
    std::os::unix::fs::symlink(&store, &alias).unwrap();
    let done = look(&store, Some(&alias.join("captured-via-alias")));
    assert!(!done.status.success());
    assert!(String::from_utf8_lossy(&done.stderr).contains("inside the store"));
    assert!(!store.join("captured-via-alias").exists());
}

fn copy(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "copy"])
        .arg(home.join("store"))
        .arg("--")
        .args(args)
        .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
        .env("HOME", home);
    command
}

fn copies(home: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(home.join(".cache/agent-company/store-copies"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect()
}

fn copied_store(home: &Path) -> rusqlite::Connection {
    let store = home.join("store");
    super::upgrade_test::fixture_link(&home.join("store-user"));
    for folder in [
        "credentials",
        "runtime/releases/x",
        "backups",
        "evidence",
        "sources",
        "journal-requests",
    ] {
        std::fs::create_dir_all(store.join(folder)).unwrap();
    }
    std::fs::create_dir(home.join("outside")).unwrap();
    std::fs::set_permissions(home.join("outside"), PermissionsExt::from_mode(0o500)).unwrap();
    for name in [
        "commander.key",
        "administration.key",
        "credentials/worker-a.key",
        "credentials/commander.key",
        "runtime/releases/x/ac",
        "direct-push.json",
        "push-devices.sqlite3",
        "worker-peers.json",
    ] {
        std::fs::write(store.join(name), "secret").unwrap();
    }
    rusqlite::Connection::open(store.join("conversations.sqlite3"))
        .unwrap()
        .execute_batch("CREATE TABLE sample(v)")
        .unwrap();
    let journal = rusqlite::Connection::open(store.join("journal.sqlite3")).unwrap();
    journal.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE sample(v); INSERT INTO sample VALUES (42); BEGIN; DELETE FROM sample").unwrap();
    journal
}

#[test]
fn a_copy_holds_only_committed_databases_and_ends_with_its_command() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let _writer = copied_store(home);
    let kept = home.join("kept.sqlite3");
    let neighbour = home.join(".cache/agent-company/store-copies/benchmark");
    std::fs::create_dir_all(&neighbour).unwrap();
    let done = copy(home, &["store-user", "leave", kept.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(
        (
            done.status.code(),
            String::from_utf8_lossy(&done.stdout).as_ref(),
            String::from_utf8_lossy(&done.stderr).as_ref(),
        ),
        (
            Some(7),
            "conversations.sqlite3 600\njournal.sqlite3 600\n700\n",
            ""
        )
    );
    assert_eq!(copies(home), std::slice::from_ref(&neighbour));
    let outside = std::fs::metadata(home.join("outside")).unwrap();
    assert_eq!(outside.permissions().mode() & 0o777, 0o500);
    let value: i64 = rusqlite::Connection::open(kept)
        .unwrap()
        .query_row("SELECT v FROM sample", [], |row| row.get(0))
        .unwrap();
    assert_eq!(value, 42);
    std::fs::rename(home.join("store"), &neighbour).unwrap();
    std::os::unix::fs::symlink(&neighbour, home.join("store")).unwrap();
    let refused = copy(home, &["true"]).output().unwrap();
    assert!(!refused.status.success());
    let error = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(error.contains("inside the folder for copies"), "{error}");
    assert!(neighbour.join("journal.sqlite3").is_file());
}

#[test]
fn a_stopped_copy_is_removed_and_a_killed_owners_copy_by_the_next_run() {
    use rustix::process::{Pid, Signal, kill_process};
    use std::io::Read;
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path();
    let _writer = copied_store(home);
    std::fs::remove_file(home.join("store/conversations.sqlite3")).unwrap();
    let hold = ["store-user", "hold"];
    let start = |args: &[&str]| {
        let mut owner = copy(home, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = [0];
        owner
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut ready)
            .unwrap();
        owner
    };
    let stop = |owner: &mut std::process::Child, signal| {
        kill_process(Pid::from_raw(owner.id() as i32).unwrap(), signal).unwrap();
        let input = owner.stdin.take();
        let status = owner.wait().unwrap();
        drop(input);
        status.code()
    };
    let mut live = start(&hold);
    let owned = copies(home);
    assert_eq!(owned.len(), 1);
    assert_eq!(stop(&mut start(&hold), Signal::TERM), Some(143));
    assert_eq!(copies(home), owned);
    let mut deaf = start(&["nohup", "store-user", "nap"]);
    assert_eq!(stop(&mut deaf, Signal::HUP), Some(137));
    assert_eq!(copies(home), owned);
    assert_eq!(stop(&mut start(&hold), Signal::KILL), None);
    assert_eq!(copies(home).len(), 2);
    let next = copy(home, &hold).stdin(Stdio::null()).output().unwrap();
    assert!(next.status.success());
    assert_eq!(copies(home), owned);
    drop(live.stdin.take());
    assert!(live.wait().unwrap().success());
    assert_eq!(copies(home), Vec::<std::path::PathBuf>::new());
}

#[test]
fn installed_capture_keeps_the_callers_reply_routes_and_main_marker() {
    use std::fs;
    let mut w = Workspace::new();
    let thread = super::conversation::start(&w);
    let root = w.directory.path();
    let run = root.join("run");
    let route = run.join("agent-company/replies").join(&thread);
    assert_eq!(fs::read_dir(&route).unwrap().count(), 1);
    let before = digest(&run);
    w.stop();
    let root = w.directory.path();
    let current = w.store.join("runtime/current");
    fs::create_dir_all(current.join("workspace")).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), current.join("ac")).unwrap();
    fs::write(current.join("workspace/index.html"), "page").unwrap();
    let web = root.join("builtin-checkout/web");
    fs::create_dir_all(&web).unwrap();
    fs::create_dir(root.join("photos")).unwrap();
    let source = root.join("photo-source");
    fs::create_dir(&source).unwrap();
    let template = root.join("photo-template");
    fs::create_dir(&template).unwrap();
    for (height, width, name) in [(844, 390, "phone.png"), (800, 1280, "desktop.png")] {
        let file = fs::File::create(template.join(name)).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![255; width as usize * height as usize * 3])
            .unwrap();
    }
    for page in [
        "level0",
        "repository",
        "goal-board",
        "postit",
        "files",
        "links",
    ] {
        fs::copy(
            template.join("phone.png"),
            source.join(format!("{page}-390x844-touch.png")),
        )
        .unwrap();
        fs::copy(
            template.join("desktop.png"),
            source.join(format!("{page}-1280x800.png")),
        )
        .unwrap();
    }
    fs::write(web.join("playwright.config.ts"), "").unwrap();
    super::upgrade_test::fixture_link(&root.join("node"));
    let done = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look"])
        .arg(&w.store)
        .arg(root.join("photos"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("AC_LOOK_WEB_DIR", web)
        .env("SERIAL_FIXTURE", root)
        .env("PATH", root)
        .env("HOME", root)
        .env("XDG_RUNTIME_DIR", &run)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(String::from_utf8_lossy(&done.stdout).contains("Captured into"));
    let scratch = fs::read_to_string(root.join("look-mode")).unwrap();
    assert_eq!(scratch, "40700");
    assert!(root.join("photos/rules.json").is_file());
    assert_eq!(
        fs::read_dir(root.join("photos"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
            .count(),
        12
    );
    assert_eq!(digest(&run), before);
    assert_eq!(copies(root), Vec::<std::path::PathBuf>::new());
}

#[test]
fn a_checkout_without_the_capture_script_is_named() {
    use std::fs;
    let mut w = Workspace::new();
    w.stop();
    let root = w.directory.path();
    let current = w.store.join("runtime/current");
    fs::create_dir_all(current.join("workspace")).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ac"), current.join("ac")).unwrap();
    fs::write(current.join("workspace/index.html"), "page").unwrap();
    let web = root.join("old/web");
    fs::create_dir_all(&web).unwrap();
    // An earlier configuration only exports settings, so node exits 0 and measures nothing.
    fs::write(web.join("playwright.config.ts"), "").unwrap();
    std::os::unix::fs::symlink("/usr/bin/true", root.join("node")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look"])
        .arg(&w.store)
        .arg(root.join("photos"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("AC_LOOK_WEB_DIR", &web)
        .env("PATH", root)
        .env("HOME", root)
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(!done.status.success());
    assert!(
        error.contains(&format!(
            "{} exited without measurements",
            web.join("playwright.config.ts").display()
        )),
        "{error}"
    );
    assert!(!root.join("photos/rules.json").exists());
    assert_eq!(copies(root), Vec::<std::path::PathBuf>::new());
    let made = fs::metadata(root.join("photos")).unwrap();
    assert_eq!(std::os::unix::fs::MetadataExt::mode(&made), 0o40700);
}
