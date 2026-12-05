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
    let executable = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("src/{domain}/spec/.lake/build/bin/{domain}spec"));
    let mut child = Command::new(executable)
        .arg(operation)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(cases).unwrap())
        .unwrap();
    serde_json::from_value(crate::test_process::json(child.wait_with_output().unwrap())).unwrap()
}
