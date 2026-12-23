use super::append;
use std::{env, fs, io::Write, path::Path, process::exit};

const READING: &str = r#"[
{"screen":"level0","size":"390x844-touch","file":"level0-390x844-touch.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"level0","size":"1280x800","file":"level0-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"repository","size":"390x844-touch","file":"repository-390x844-touch.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"repository","size":"1280x800","file":"repository-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"goal-board","size":"390x844-touch","file":"goal-board-390x844-touch.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"goal-board","size":"1280x800","file":"goal-board-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"postit","size":"390x844-touch","file":"postit-390x844-touch.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"postit","size":"1280x800","file":"postit-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"files","size":"390x844-touch","file":"files-390x844-touch.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"files","size":"1280x800","file":"files-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"links","size":"390x844-touch","file":"links-390x844-touch.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]},
{"screen":"links","size":"1280x800","file":"links-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[],"shortcuts":[]}
]"#;

pub(super) fn run(root: &Path, program: &str, args: &[&str]) {
    match (program, args) {
        ("cargo", ["build", ..]) => {
            if !root.join("screen-ac").exists() {
                writeln!(append(&root.join("failed-builds")), "build").unwrap();
                println!("TOKEN=fixture_private_123");
                eprintln!("fixture build unavailable: missing web dependency");
                exit(1);
            }
            fs::create_dir_all("target/debug").unwrap();
            let binary = "target/debug/ac";
            let candidate = Path::new("web/second").is_file();
            let mode = fs::read_to_string(root.join("output-mode")).unwrap_or_default();
            let source = match (candidate, mode.as_str()) {
                (false, "baseline-exit") => env::current_exe().unwrap(),
                (true, mode) if mode.starts_with("candidate-exit") => env::current_exe().unwrap(),
                _ => root.join("screen-ac"),
            };
            fs::copy(source, binary).unwrap();
            if candidate && mode == "launch-error" {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(binary, fs::Permissions::from_mode(0o600)).unwrap();
            }
        }
        ("cargo", ["xtask", "web-bootstrap"]) => fs::write("web/packages", "").unwrap(),
        ("cargo", ["xtask", "workspace-view"]) => {
            env::set_current_dir("web").unwrap();
            fs::remove_file("packages").unwrap();
            fs::create_dir_all("dist/workspace").unwrap();
            if Path::new("second").is_file()
                && let Ok(mode) = fs::read_to_string(root.join("output-mode"))
            {
                let index = Path::new("dist/workspace/index.html");
                let prior = fs::read_to_string(index).unwrap_or_else(|_| "absent".to_owned());
                fs::write(root.join("prior-index"), &prior).unwrap();
                if mode == "missing" {
                    if index.exists() {
                        fs::remove_file(index).unwrap();
                    }
                    return;
                }
                if mode == "noop" {
                    return;
                }
                if mode == "malformed" {
                    fs::write(index, "invalid page").unwrap();
                    return;
                }
            }
            fs::write("dist/workspace/index.html", "<head></head>").unwrap();
            if Path::new("second").is_file()
                && fs::read_to_string(root.join("output-mode"))
                    .is_ok_and(|mode| mode.starts_with("candidate-exit-"))
            {
                fs::write("dist/workspace/exit-after-ready", "").unwrap();
            }
        }
        ("node", [driver]) => {
            assert_eq!(
                Path::new(driver),
                root.join("builtin-checkout/web/playwright.config.ts")
            );
            let out = std::path::PathBuf::from(env::var_os("AC_LOOK_OUTDIR").unwrap());
            let mark = std::path::PathBuf::from(env::var_os("AC_LOOK_COMPLETE").unwrap());
            let scratch = fs::metadata(mark.parent().unwrap()).unwrap();
            let mode = std::os::unix::fs::MetadataExt::mode(&scratch);
            fs::write(root.join("look-mode"), format!("{mode:o}")).unwrap();
            if root.join("product-observation").exists() {
                fs::write(
                    env::var_os("AC_LOOK_OBSERVATION").unwrap(),
                    "expected region missing",
                )
                .unwrap();
                eprintln!("fixture product observation");
                exit(1);
            }
            let mode = fs::read_to_string(root.join("output-mode")).unwrap_or_default();
            if out.ends_with("after") && mode == "candidate-exit-ready" {
                eprintln!("fixture connection refused");
                exit(1);
            }
            if out.ends_with("after") && mode == "candidate-partial" {
                fs::write(env::var_os("AC_LOOK_MEASUREMENTS").unwrap(), "[{").unwrap();
                eprintln!("fixture stopped before the complete mark");
                exit(1);
            }
            if root.join("pause-driver").exists() {
                writeln!(append(&root.join("failed-drivers")), "driver").unwrap();
                eprintln!("fixture browser unavailable: Cannot find module '@playwright/test'");
                exit(1);
            }
            if root.join("baseline-empty").exists() && out.ends_with("before") {
                fs::write(env::var_os("AC_LOOK_COMPLETE").unwrap(), "complete").unwrap();
                return;
            }
            if root.join("baseline-empty-candidate-invalid").exists() {
                fs::write(env::var_os("AC_LOOK_COMPLETE").unwrap(), "complete").unwrap();
                return;
            }
            if root.join("idle-driver").exists()
                || (root.join("idle-driver-after").exists() && out.ends_with("after"))
            {
                return;
            }
            if root.join("complete-without-measurements").exists() {
                fs::write(env::var_os("AC_LOOK_COMPLETE").unwrap(), "complete").unwrap();
                eprintln!("fixture completed without measurements");
                exit(1);
            }
            if root.join("later-browser-failure").exists() && out.ends_with("after") {
                writeln!(append(&root.join("failed-drivers")), "later driver").unwrap();
                eprintln!("later browser unavailable");
                exit(1);
            }
            if root.join("partial-after-cleanup-failure").exists() && out.ends_with("after") {
                use std::os::unix::fs::PermissionsExt;
                let partial = out.join("partial");
                fs::create_dir_all(&partial).unwrap();
                fs::write(partial.join("unfinished"), "partial browser output").unwrap();
                fs::set_permissions(&partial, fs::Permissions::from_mode(0o500)).unwrap();
                writeln!(append(&root.join("failed-drivers")), "later driver").unwrap();
                eprintln!("later browser unavailable");
                exit(1);
            }
            let reading = if root.join("baseline-empty-rule").exists() && out.ends_with("after") {
                READING.replacen(r#""overflow":0"#, r#""overflow":1"#, 1)
            } else {
                READING.to_owned()
            };
            fs::write(env::var_os("AC_LOOK_MEASUREMENTS").unwrap(), reading).unwrap();
            let source = if root.join("photo-source").is_dir() {
                root.join("photo-source")
            } else {
                root.join("photos")
            };
            for file in fs::read_dir(source).unwrap().flatten() {
                fs::copy(file.path(), out.join(file.file_name())).unwrap();
            }
            if out.ends_with("before") && root.join("output-mode").exists() {
                fs::write(root.join("baseline-driver"), "").unwrap();
            }
            if root.join("malformed-after").exists() && out.ends_with("after") {
                fs::write(out.join("level0-1280x800.png"), "not a PNG").unwrap();
                return;
            }
            if root.join("cleanup-failure").exists() {
                fs::write(env::var_os("AC_LOOK_COMPLETE").unwrap(), "complete").unwrap();
                if out.ends_with("after") {
                    fs::rename(root.join("paused"), root.join("ci")).unwrap();
                }
                eprintln!("fixture browser cleanup failed");
                exit(1);
            }
            if out.ends_with("after") {
                fs::rename(root.join("paused"), root.join("ci")).unwrap();
            }
        }
        _ => panic!("unexpected screen command {program} {args:?}"),
    }
}

pub(super) fn store_user(args: &[&str]) {
    use std::os::unix::fs::PermissionsExt;
    let store = std::path::PathBuf::from(env::var_os("AC_STORE_COPY").unwrap());
    let seal = || {
        let nested = store.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("file"), "").unwrap();
        let outside = Path::new(&env::var_os("HOME").unwrap()).join("outside");
        std::os::unix::fs::symlink(outside, nested.join("link")).unwrap();
        for folder in [&nested, &store] {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o500)).unwrap();
        }
    };
    match args {
        ["hold"] => {
            seal();
            print!("r");
            std::io::stdout().flush().unwrap();
            std::io::copy(&mut std::io::stdin(), &mut std::io::sink()).unwrap();
        }
        ["nap"] => {
            print!("r");
            std::io::stdout().flush().unwrap();
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        ["linger"] => {
            while store.exists() {
                let _ = fs::write(store.join("late"), "more");
            }
        }
        ["leave", kept] => {
            let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
            let mut files: Vec<_> = fs::read_dir(&store)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
            files.sort();
            for file in files {
                let name = file.file_name().unwrap().to_str().unwrap();
                println!("{name} {:o}", mode(&file));
            }
            println!("{:o}", mode(store.ancestors().nth(2).unwrap()));
            fs::copy(store.join("journal.sqlite3"), kept).unwrap();
            std::process::Command::new(env::args().next().unwrap())
                .arg("linger")
                .spawn()
                .unwrap();
            seal();
            exit(7);
        }
        _ => panic!("unexpected store command {args:?}"),
    }
}
