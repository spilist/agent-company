//! Local GitHub issue double.
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::exit,
};

fn issue(dir: &Path, method: &str) {
    writeln!(super::append(&dir.join("calls")), "{method}").unwrap();
    let path = dir.join("remote.json");
    if method != "GET" {
        let mut issue: Value = serde_json::from_reader(io::stdin()).unwrap();
        issue["number"] = json!(42);
        issue["html_url"] = json!("https://github.com/example/project/issues/42");
        for label in issue["labels"].as_array_mut().unwrap() {
            *label = json!({"name":label});
        }
        fs::write(&path, issue.to_string()).unwrap();
        if std::env::var_os("AC_LOST_REPLY").is_some_and(|v| !v.is_empty()) {
            exit(1);
        }
    }
    println!("{}", fs::read_to_string(path).unwrap());
}

pub fn run(kind: &str, dir: &Path, args: &[&str]) {
    assert_eq!(kind, "github-issues");
    let method = args.iter().position(|arg| *arg == "--method").unwrap() + 1;
    issue(dir, args[method]);
}
