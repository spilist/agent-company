use super::*;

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

#[test]
fn look_copies_the_store_without_the_runtime_backups_or_captures() {
    let directory = tempfile::tempdir().unwrap();
    let from = directory.path().join("store");
    for dir in [
        "credentials",
        "runtime/releases/x",
        "backups",
        "evidence",
        "sources",
        "journal-requests",
    ] {
        std::fs::create_dir_all(from.join(dir)).unwrap();
    }
    let source = rusqlite::Connection::open(from.join("journal.sqlite3")).unwrap();
    source.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE sample(v); INSERT INTO sample VALUES (42); BEGIN; DELETE FROM sample").unwrap();
    std::fs::write(from.join("credentials/commander.key"), "secret").unwrap();
    std::fs::write(from.join("runtime/releases/x/ac"), "ac").unwrap();
    let to = directory.path().join("copy");
    ac_cli::workspace::look::copy_store(&from, &to).unwrap();
    assert_eq!(
        rusqlite::Connection::open(to.join("journal.sqlite3"))
            .unwrap()
            .query_row("SELECT v FROM sample", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        42
    );
    assert_eq!(
        std::fs::read(to.join("credentials/commander.key")).unwrap(),
        b"secret"
    );
    for skipped in [
        "runtime",
        "backups",
        "evidence",
        "sources",
        "journal-requests",
    ] {
        assert!(!to.join(skipped).exists(), "{skipped}");
    }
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
    let made = fs::metadata(root.join("photos")).unwrap();
    assert_eq!(std::os::unix::fs::MetadataExt::mode(&made), 0o40700);
}
