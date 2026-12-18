//! The queue closes an integration it superseded once the report's commit is on main.
use super::{helpers::wait, run};
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Offer two open integrations while the last merge is being installed. Number 30 is the first
/// integration of decision-a, whose commit never lands. Number 31 is the integration of the web
/// report that failed its screen comparison, whose commit the merge in flight carries.
pub(super) fn offer(root: &Path, repo: &Path) {
    let created = fs::read(root.join("created")).unwrap();
    let created: Vec<Value> = serde_json::Deserializer::from_slice(&created)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    let owner = json!({"full_name":"spilist/agent-company"});
    let open: Vec<Value> = [(30, 0), (31, 3)]
        .into_iter()
        .map(|(number, turn)| {
            let branch = created[turn]["head"].as_str().unwrap();
            let head = run(repo, &["rev-parse", &format!("origin/{branch}")]);
            json!({"number":number,"node_id":"pr","state":"open","body":"Fixture",
                "head":{"ref":branch,"sha":head,"repo":owner},"base":{"ref":"main","repo":owner}})
        })
        .collect();
    assert!(
        !root.join("closed").exists(),
        "nothing is closed before the report lands"
    );
    let staged = root.join("staging");
    fs::write(&staged, Value::from(open).to_string()).unwrap();
    fs::rename(staged, root.join("open")).unwrap();
}

/// After the installation only the superseded integration was closed. The sweep reads pull
/// requests in number order, so number 30 was already judged when 31 is closed.
pub(super) fn check(root: &Path) {
    let closed = || fs::read_to_string(root.join("closed")).unwrap_or_default();
    wait(root, "superseded integration closed", || {
        closed().contains("pulls/31")
    });
    let closed: Vec<Value> = closed()
        .lines()
        .map(|sent| serde_json::from_str(sent).unwrap())
        .collect();
    assert_eq!(closed.len(), 1, "{closed:?}");
    assert_eq!(closed[0]["path"], "repos/spilist/agent-company/pulls/31");
    assert_eq!(closed[0]["request"]["state"], "closed");
}
