use super::Workspace;
use super::helpers::handoff_while_waiting;
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) fn handoff_and_approve(
    w: &mut Workspace,
    root: &Path,
    task: &str,
    report: &str,
    head: &str,
    prior: &str,
) {
    handoff_while_waiting(w, root, task, report, head, prior);
    let main = w.show()["main_brief"]["main_session"]
        .as_str()
        .unwrap()
        .to_owned();
    let basis = &crate::conversation::thread(w, task)["basis"];
    let asked = w.apply(
        "accept-without-screen",
        &main,
        json!({"operation":"question","thread":task,"basis":basis,
            "body":"Install with the recorded screen failure?",
            "grounds":"Screen capture was unavailable because the browser failed; review passed.",
            "options":[format!("Install {head}"),"Hold"],"respondent":main,"affects":[],"supersedes":null}),
    );
    w.apply(
        "accept-without-screen-answer",
        &main,
        json!({"operation":"answer","question":"accept-without-screen","thread":task,
            "basis":asked["result"]["response_basis"],"body":format!("Install {head}")}),
    );
}

pub(super) fn assert_record(path: &Path, merged: &str) {
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let screens = &saved["screens"];
    assert_eq!(screens["merge"], merged);
    assert_eq!(screens["outcome"], "capture unavailable");
    assert!(
        screens["reason"]
            .as_str()
            .unwrap()
            .contains("Screen browser failed")
    );
}

pub(super) fn assert_installed(store: &Path, installed: &str) {
    let db = rusqlite::Connection::open(store.join("journal.sqlite3")).unwrap();
    let mut installed_detail = db
        .prepare(
            "SELECT json_extract(request,'$.command.body') FROM workspace_requests
             WHERE json_extract(request,'$.command.operation')='comment'
               AND json_extract(request,'$.command.body') LIKE '%Installed %'",
        )
        .unwrap();
    let details = installed_detail
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect::<Vec<_>>();
    assert!(
        details.iter().any(|body| {
            body.contains("보고 ws-second-report의 독립 검토")
                && body.contains(&format!("Installed {installed}"))
                && body.contains("capture unavailable")
                && body.contains("Screen browser failed")
        }),
        "installed screen failure reason missing for {installed}: {details:?}"
    );
}
