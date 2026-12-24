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
                eprintln!("ERR_PNPM token=SYNTHETIC");
            }
            exit(1);
        }
    };
    match (program, args) {
        ("cargo", ["xtask", "upgrade"]) => {
            let rev = env::var("AC_INSTALL_REVISION").unwrap();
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
                let mut child = std::process::Command::new("sleep")
                    .arg("60")
                    .spawn()
                    .unwrap();
                writeln!(append(Path::new(&marker)), "{}", child.id()).unwrap();
                std::thread::spawn(move || child.wait());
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
        ("pnpm", ["fetch"]) => fail_after_output("fetch"),
        ("pnpm", ["install", "--frozen-lockfile", filters @ ..]) => {
            let settings = fs::read_to_string("pnpm-workspace.yaml").unwrap();
            assert!(settings.lines().any(|line| line == "ignoreScripts: true"));
            for project in [
                "package.json",
                "web/package.json",
                "vendor/overlord/package.json",
            ] {
                assert!(Path::new(project).is_file(), "{project}");
            }
            if filters.is_empty() {
                let stage = env::current_dir().unwrap();
                assert!(stage.ends_with(".tools/upgrade-stage"), "{stage:?}");
                fs::create_dir("node_modules").unwrap();
            }
            fs::create_dir_all("node_modules/.pnpm").unwrap();
            fs::copy("pnpm-lock.yaml", "node_modules/.pnpm/lock.yaml").unwrap();
            for filter in filters {
                let project = Path::new(filter.strip_prefix("--filter=").unwrap());
                let bin = project.join("node_modules/.bin");
                fs::create_dir_all(&bin).unwrap();
                fs::copy("pnpm-lock.yaml", bin.join("lock")).unwrap();
            }
            if !filters.is_empty() {
                writeln!(append(&store.join("calls")), "{}", filters.join(" ")).unwrap();
                return;
            }
            assert!(Path::new("../ready").is_file());
            fail_after_output("dependency");
        }
        ("pnpm", ["run", "workspace"]) => {
            let lock = fs::read("../pnpm-lock.yaml").unwrap();
            assert_eq!(lock, b"new");
            assert_eq!(lock, fs::read("../node_modules/.pnpm/lock.yaml").unwrap());
            assert!(Path::new("../vendor/overlord/web/data").is_file());
            fs::create_dir_all("dist/workspace").unwrap();
            fail_after_output("assets");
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
