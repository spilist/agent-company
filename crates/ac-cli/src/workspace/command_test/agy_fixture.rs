use super::*;

pub(crate) fn start_agy(root: &Path, name: &str) -> (std::process::Child, Value) {
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    let mut child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "enter", name])
        .env("AC_SLOTS", root.join("slots"))
        .env("HOME", root.join("wrong"))
        .env("TMUX_PANE", "%5")
        .spawn()
        .unwrap();
    until("ACP session", || {
        assert!(child.try_wait().unwrap().is_none());
        files.join("acp").exists().then_some(())
    });
    let pid = fs::read_to_string(files.join("agent"))
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let live = pane(
        "%5",
        "agy",
        "acp-session",
        "idle",
        json!({"state_approx":true,"pid":pid,"started":6,"cwd":tree}),
    );
    (child, live)
}

pub(crate) fn report_agy(w: &Workspace, name: &str, tree: &Path) {
    let request: Value = until("ACP prompt", || {
        serde_json::from_slice(&fs::read(tree.join(".worker/seen")).ok()?).ok()
    });
    assert_eq!(request["method"], "session/prompt");
    assert_eq!(request["params"]["sessionId"], "acp-session");
    assert_eq!(
        request["params"]["prompt"][0]["text"],
        format!(
            "Read the file {}/.worker/.ac/prompt.txt and do what it says.",
            tree.display()
        )
    );
    w.apply(
        "agy-take",
        name,
        json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}),
    );
    w.apply("agy-report",name,json!({"operation":"report","task":TASK,"expected":w.basis_for(TASK),"sortie":"ws-agy-take","summary":"Completed.","evidence":[{"reference":"fixture","observation":"One turn."}]}));
}
