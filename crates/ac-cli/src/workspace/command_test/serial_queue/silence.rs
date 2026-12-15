//! The queue silence interval: a wait file twenty minutes old and main's judgments after it.
use super::Workspace;
use serde_json::{Value, json};
use std::{fs, path::Path, time::Duration};

pub(crate) fn elapsed(
    repo: &Path,
    task: &str,
    report: &str,
    source: &str,
    head: &str,
    base: &str,
) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let key: String = Sha256::digest(task.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let path = repo.join(format!(".git/ac-review-wait-{key}"));
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let tick = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let start =
        i64::try_from(Duration::try_from(tick).unwrap().as_nanos()).unwrap() - 1_200_000_000_000;
    let row = json!({"revision":["spilist/agent-company",7,task,report,source,head,base,boot.trim()],"since":1000,"tick":start});
    fs::write(&path, row.to_string()).unwrap();
    path
}

pub(crate) fn notice(w: &Workspace, task: &str, prior: &Value) -> Value {
    super::super::super::until("updated discussion notice", || {
        w.show()["comments"].as_array()?.iter().find_map(|c| {
            if c["thread"] != task || !c["id"].as_str()?.starts_with("review-needed-") {
                return None;
            }
            let current: Value =
                serde_json::from_str(c["body"].as_str()?.split_once("docs/Landing.md for ")?.1)
                    .ok()?;
            (current != *prior).then_some(current)
        })
    })
}

/// Main's judgment after the queue silence interval, then again after late inline feedback.
pub(crate) fn judge_silence(w: &Workspace, task: &str, report: &str, prior: &Value) {
    let review = notice(w, task, prior);
    let mut body = json!({"review":review,"verdict":"pass"});
    if prior.is_null() {
        assert!(
            review["observation"]
                .as_str()
                .unwrap()
                .contains("Internal review required")
        );
        body["internal_passes"] = json!(["first", "second"]);
    } else {
        assert!(
            review["reference"]
                .as_str()
                .unwrap()
                .contains("issuecomment-12")
        );
        assert!(!w.store.join("landing-install.json").exists());
    }
    w.apply(&format!("review-{report}-{}", prior.is_null()), "worker-b",
        json!({"operation":"comment","landing_review":true,"thread":task,"report":report,"body":body.to_string()}));
}
