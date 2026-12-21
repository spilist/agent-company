use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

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
        "workspace/schedule" => "schedulespec".to_owned(),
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

pub trait Case: Sized {
    fn read(value: &Value) -> Self;
    fn show(&self) -> Value;
}

impl Case for bool {
    fn read(value: &Value) -> Self {
        value.as_bool().unwrap()
    }
    fn show(&self) -> Value {
        json!(self)
    }
}

impl Case for u64 {
    fn read(value: &Value) -> Self {
        value.as_u64().unwrap()
    }
    fn show(&self) -> Value {
        json!(self)
    }
}

impl Case for String {
    fn read(value: &Value) -> Self {
        value.as_str().unwrap().to_owned()
    }
    fn show(&self) -> Value {
        json!(self)
    }
}

impl<T: Case> Case for Option<T> {
    fn read(value: &Value) -> Self {
        (!value.is_null()).then(|| T::read(value))
    }
    fn show(&self) -> Value {
        self.as_ref().map_or(Value::Null, T::show)
    }
}

impl<T: Case> Case for Vec<T> {
    fn read(value: &Value) -> Self {
        value.as_array().unwrap().iter().map(T::read).collect()
    }
    fn show(&self) -> Value {
        self.iter().map(T::show).collect()
    }
}

impl<A: Case, B: Case> Case for (A, B) {
    fn read(value: &Value) -> Self {
        (A::read(&value[0]), B::read(&value[1]))
    }
    fn show(&self) -> Value {
        json!([self.0.show(), self.1.show()])
    }
}

pub type Rule = fn(&str, &[Value]) -> Option<Value>;

const AUXILIARY: &[&str] = &[
    "provider",
    "delivery-manual",
    "workspace-manual",
    "board-source",
    "repository-source",
    "compose-source",
    "docs-manual",
    "generated-output",
];

const DUTY_BRIDGE: &[&str] = &[
    "duty_key",
    "key_allowed",
    "reserved_prefix",
    "key_prefix",
    "hidden_ranges",
];

pub fn compare(spec: &str, modules: &[(&str, Rule)]) {
    let rules: Vec<(String, Vec<Vec<Value>>)> = evaluate_args(spec, &["cases"], &());
    let mut covered = std::collections::BTreeSet::new();
    for (name, rows) in rules {
        let (module, rule) = name.split_once("::").unwrap();
        if AUXILIARY.contains(&module) {
            continue;
        }
        if spec == "workspace/duty" && module == "duty" && DUTY_BRIDGE.contains(&rule) {
            continue;
        }
        let run = modules.iter().find(|(known, _)| *known == module);
        let run = run
            .unwrap_or_else(|| panic!("{name}: no Rust module is listed"))
            .1;
        assert!(!rows.is_empty(), "{name}: no samples");
        for row in rows {
            let (expected, arguments) = row.split_last().unwrap();
            let actual = run(rule, arguments);
            assert_eq!(actual.as_ref(), Some(expected), "{name} {arguments:?}");
        }
        covered.insert(module.to_owned());
    }
    let listed = modules.iter().map(|(module, _)| (*module).to_owned());
    assert_eq!(covered, listed.collect(), "{spec}");
}
