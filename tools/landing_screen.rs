use super::append;
use std::{env, fs, io::Write, path::Path, process::exit};

const READING: &str = r#"[{"screen":"level0","size":"1280x800","file":"level0-1280x800.png","overflow":0,"chrome":"","squares":[],"duplicateThread":false,"boardCounts":[],"smallestControls":[]}]"#;

pub(super) fn run(root: &Path, program: &str, args: &[&str]) {
    match (program, args) {
        ("cargo", ["build", ..]) => {
            if !root.join("screen-ac").exists() {
                writeln!(append(&root.join("failed-builds")), "build").unwrap();
                eprintln!("fixture build unavailable: missing npm dependency");
                exit(1);
            }
            fs::create_dir_all("target/debug").unwrap();
            fs::copy(root.join("screen-ac"), "target/debug/ac").unwrap();
        }
        ("npm", ["ci", "--ignore-scripts"]) => (),
        ("npm", ["run", "workspace"]) => {
            fs::create_dir_all("dist/workspace").unwrap();
            fs::write("dist/workspace/index.html", "<head></head>").unwrap();
        }
        ("node", [driver]) => {
            assert_eq!(Path::new(driver), root.join("builtin-checkout/web/playwright.config.ts"));
            let out = std::path::PathBuf::from(env::var_os("AC_LOOK_OUTDIR").unwrap());
            if root.join("product-observation").exists() {
                fs::write(env::var_os("AC_LOOK_OBSERVATION").unwrap(), "expected region missing").unwrap();
                eprintln!("fixture product observation");
                exit(1);
            }
            if root.join("pause-driver").exists() {
                writeln!(append(&root.join("failed-drivers")), "driver").unwrap();
                eprintln!("fixture browser unavailable: node: error while loading shared libraries: libnss3.so: cannot open shared object file");
                exit(1);
            }
            fs::write(env::var_os("AC_LOOK_MEASUREMENTS").unwrap(), READING).unwrap();
            for file in fs::read_dir(root.join("photos")).unwrap().flatten() {
                fs::copy(file.path(), out.join(file.file_name())).unwrap();
            }
            if root.join("malformed-before").exists() {
                if out.ends_with("before") {
                    fs::write(out.join("level0-1280x800.png"), "not a PNG").unwrap();
                    return;
                }
                writeln!(append(&root.join("failed-drivers")), "later driver").unwrap();
                eprintln!("later browser unavailable");
                exit(1);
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
