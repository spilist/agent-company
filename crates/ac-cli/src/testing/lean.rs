use serde::{Serialize, de::DeserializeOwned};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub fn evaluate<T: Serialize, R: DeserializeOwned>(domain: &str, cases: &T) -> R {
    evaluate_operation(domain, "eval", cases)
}

pub fn evaluate_operation<T: Serialize, R: DeserializeOwned>(
    domain: &str,
    operation: &str,
    cases: &T,
) -> R {
    evaluate_args(domain, &[operation], cases)
}

pub fn evaluate_args<T: Serialize, R: DeserializeOwned>(
    domain: &str,
    arguments: &[&str],
    cases: &T,
) -> R {
    let binary = match domain {
        "docs" => "docspec".to_owned(),
        "issues" => "issuespec".to_owned(),
        "conversations" => "conversationspec".to_owned(),
        "slots" => "slotspec".to_owned(),
        "workspace/duty" => "dutyspec".to_owned(),
        _ => format!("{domain}spec"),
    };
    let executable = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("src/{domain}/spec/.lake/build/bin/{binary}"));
    let mut child = Command::new(&executable)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", executable.display()));
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(cases).unwrap())
        .unwrap();
    serde_json::from_value(crate::test_process::json(child.wait_with_output().unwrap())).unwrap()
}
