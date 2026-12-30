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
            println!("HTTP/2.0 200 OK");
            if page == 1 && mode != "single" {
                let host = if mode == "bad-link" {
                    "attacker.example"
                } else {
                    "api.github.com"
                };
                println!(
                    "Link: <https://{host}/repositories/42/pulls?state=open&sort=created&direction=desc&per_page=50&page=2>; rel=\"next\""
                );
            }
            println!();
            print!(
                "{}",
                fs::read_to_string(dir.join(format!("pulls-page-{page}"))).unwrap()
            );
        }
        _ => panic!("unknown external fixture"),
    }
}
