//! The queue silence interval: a wait file twenty minutes old and main's judgments after it.
use super::Workspace;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command, time::Duration};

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
    let boot = if cfg!(target_os = "linux") {
        fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap()
    } else {
        String::from_utf8(
            Command::new("/usr/sbin/sysctl")
                .args(["-n", "kern.bootsessionuuid"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    };
    let tick = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let start =
        i64::try_from(Duration::try_from(tick).unwrap().as_nanos()).unwrap() - 1_200_000_000_000;
    let row = json!({"revision":["spilist/agent-company",7,task,report,source,head,base,boot.trim()],"since":1000,"tick":start});
    fs::write(&path, row.to_string()).unwrap();
    path
}

pub(crate) fn main_posts(w: &Workspace, key: &str) {
    let body = json!({"operation":"comment","thread":"ws-first-task","body":"Watching."});
    w.apply(key, "worker-b", body);
}

pub(crate) fn as_patrol(db: &rusqlite::Connection, key: &str) {
    let marked =
        "UPDATE workspace_requests SET receipt=json_set(receipt,'$.origin','patrol') WHERE key=?1";
    assert_eq!(db.execute(marked, [key]).unwrap(), 1);
}

pub(crate) fn judge_silence(w: &Workspace, task: &str, report: &str, review: &Value) {
    assert!(
        review["observation"]
            .as_str()
            .unwrap()
            .contains("Internal review required")
    );
    let body = json!({"review":review,"verdict":"pass","internal_passes":["first","second"]});
    w.apply(&format!("review-{report}-silence"), "worker-b",
        json!({"operation":"comment","landing_review":true,"thread":task,"report":report,"body":body.to_string()}));
}
