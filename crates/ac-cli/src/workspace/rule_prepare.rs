use super::{Command, Value, Workspace, success};
use std::process::Output;

pub(super) fn output(workspace: &Workspace, key: &str, actor: &str, command: Value) -> Output {
    if command["operation"] == "question"
        && let Some(thread) = command["thread"].as_str()
        && let Some(options) = command["options"].as_array()
    {
        prepare(workspace, actor, thread, options);
    }
    workspace.command(key, actor, command).output().unwrap()
}

fn prepare(workspace: &Workspace, actor: &str, thread: &str, options: &[Value]) {
    let options = options.iter().filter_map(Value::as_str).collect::<Vec<_>>();
    if !options.iter().any(|option| {
        option.strip_prefix("Install ").is_some_and(|commit| {
            matches!(commit.len(), 40 | 64) && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
    }) {
        return;
    }
    let mut prepare = Command::new(env!("CARGO_BIN_EXE_ac"));
    prepare
        .args(["workspace", "rule-changes"])
        .arg(&workspace.endpoint)
        .arg(workspace.credential(actor))
        .arg(thread);
    for option in options {
        prepare.args(["--option", option]);
    }
    success(prepare.output().unwrap());
}
