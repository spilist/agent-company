use super::append;
use std::{env, fs, io::Write, path::Path, process::exit};

pub(super) fn build(program: &str, args: &[&str]) {
    let store = env::var_os("AC_STORE").unwrap();
    let store = Path::new(&store);
    let outcome = env::var("OUTCOME").unwrap_or_default();
    let fail_after_output = |step: &str| {
        if outcome == step {
            if step == "release" {
                eprintln!("error: No such file or directory (os error 2) at /srv/SYNTHETIC/x");
            } else {
                eprintln!("npm ERR! token=SYNTHETIC");
            }
            exit(1);
        }
    };
    match (program, args) {
        ("cargo", ["xtask", "upgrade"]) => {
            let rev = env::var("AC_INSTALL_REVISION").unwrap();
            let gate = store.join("serial");
            if gate.is_file() {
                fs::File::open(gate).unwrap().lock().unwrap();
            }
            let pending = store.join("runtime/upgrade-pending");
            assert!(
                fs::read_to_string(&pending)
                    .unwrap()
                    .trim_end()
                    .ends_with(&rev)
            );
            if outcome == "compiler" {
                exit(1);
            }
            if let Some(xtask) = env::var_os("XTASK") {
                let status = std::process::Command::new(xtask)
                    .arg("upgrade")
                    .status()
                    .unwrap();
                exit(status.code().unwrap_or(1));
            }
            assert_eq!(env::var("AC_UPGRADE_REVISION").unwrap(), rev);
            if store.join("check-settings").is_file() {
                assert_eq!(
                    Path::new(&env::var_os("AC_SETTINGS").unwrap()),
                    store.parent().unwrap().join("nondefault-settings.env")
                );
            }
            if store.join("fail-upgrade").is_file() {
                eprintln!("No such file or directory (os error 2)");
                fs::write(store.join("upgrade-failed"), &rev).unwrap();
                exit(2);
            }
            fs::create_dir_all(store.join("runtime/current")).unwrap();
            fs::write(store.join("runtime/current/revision"), rev).unwrap();
            fs::remove_file(pending).unwrap();
        }
        (
            "cargo",
            [
                "xtask",
                target @ ("bootstrap-tools" | "formal" | "context-hook-build"),
            ],
        ) => {
            writeln!(append(&store.join("calls")), "{target}").unwrap();
            if *target == "bootstrap-tools" {
                fs::write(".tools/ready", "").unwrap();
            }
            if *target == "context-hook-build"
                && let Some(marker) = env::var_os("LINGER")
            {
                std::process::Command::new("/bin/sh")
                    .args([
                        "-c",
                        "i=0; while [ -e \"$0\" ] && [ $i -lt 60 ]; do sleep 1; i=$((i+1)); done",
                    ])
                    .arg(marker)
                    .spawn()
                    .unwrap();
            }
            fail_after_output(target);
        }
        ("cargo", ["build", "--release", "--locked", "-p", "ac-cli"]) => {
            assert!(Path::new(".tools/ready").is_file());
            fs::write(".tools/upgrade-stage/release", "").unwrap();
            fail_after_output("release");
        }
        ("git", ["rev-parse", "--path-format=absolute", "--git-common-dir"]) => {
            println!("{}", store.parent().unwrap().join("primary/.git").display())
        }
        ("npm", ["--version"]) => {
            let pinned = env::args_os().next().is_some_and(|program| {
                Path::new(&program)
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|name| name == "pinned")
            });
            println!(
                "{}",
                if pinned && outcome != "npm-version" {
                    "12.2.3"
                } else {
                    "0.0.0"
                }
            );
        }
        (
            "npm",
            [
                "exec",
                "--yes",
                "--package=npm@12.2.3",
                "--",
                "printenv",
                "PATH",
            ],
        ) => {
            writeln!(append(&store.join("npm-resolutions")), "npm").unwrap();
            println!(
                "{}",
                env::current_dir().unwrap().join("bin/pinned").display()
            );
        }
        ("npm", ["--prefix", prefix, action @ ..]) => {
            if *prefix == "web" {
                assert_eq!(action, ["ci", "--ignore-scripts"]);
                writeln!(append(&store.join("calls")), "web-bootstrap").unwrap();
                return;
            }
            assert_eq!(*prefix, ".tools/upgrade-stage/web");
            assert!(Path::new(".tools/ready").is_file());
            let web = Path::new(prefix);
            let lock = fs::read(web.join("package-lock.json")).unwrap();
            assert_eq!(lock, b"new");
            let installed = web.join("node_modules/installed");
            match action {
                ["ci", "--ignore-scripts"] => {
                    fs::create_dir(web.join("node_modules")).unwrap();
                    fs::write(installed, lock).unwrap();
                    fail_after_output("dependency");
                }
                ["run", "workspace"] => {
                    assert_eq!(lock, fs::read(installed).unwrap());
                    assert!(web.join("../vendor/overlord/web/data").is_file());
                    fs::create_dir_all(web.join("dist/workspace")).unwrap();
                    fail_after_output("assets");
                }
                _ => panic!("unexpected npm action {args:?}"),
            }
        }
        ("ac", ["workspace", "upgrade", target, _, assets, rev]) => {
            assert_eq!(store, Path::new(target));
            assert!(Path::new(assets).is_dir());
            assert!(Path::new(".tools/upgrade-stage/release").is_file());
            let current = store.join("runtime/current");
            fs::create_dir_all(&current).unwrap();
            fs::write(
                current.join("revision"),
                if outcome == "wrong" { "wrong" } else { rev },
            )
            .unwrap();
            if outcome == "error" {
                exit(7);
            }
        }
        _ => panic!("unexpected {program} arguments {args:?}"),
    }
}
