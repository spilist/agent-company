use std::{fs, path::Path, process::exit, thread, time::Duration};

pub fn run(kind: &str, dir: &Path, args: &[&str]) {
    match kind {
        "external-check" => {
            print!(
                "{}",
                fs::read_to_string(dir.join("external-words")).unwrap()
            );
            exit(
                fs::read_to_string(dir.join("level"))
                    .unwrap()
                    .parse()
                    .unwrap(),
            );
        }
        "external-gh" => {
            let mode = fs::read_to_string(dir.join("pulls-mode")).unwrap();
            if mode == "slow" {
                thread::sleep(Duration::from_secs(11));
            }
            let args = args.join(" ");
            let page = if args.contains("page=1") {
                1
            } else if args.contains("page=2") {
                2
            } else {
                exit(1)
            };
            if page == 2 && mode == "fail" {
                exit(1);
            }
            print!(
                "{}",
                fs::read_to_string(dir.join(format!("pulls-page-{page}"))).unwrap()
            );
        }
        _ => panic!("unknown external fixture"),
    }
}
