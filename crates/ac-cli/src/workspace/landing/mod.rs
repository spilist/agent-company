//! Landing decisions use observations from an explicitly configured provider. No production
//! provider is supplied: the provider must atomically compare base and head during merge.
pub mod generated;
mod github;
pub mod github_provider;
mod github_publish;
pub mod installer;
pub mod supervisor;
#[cfg(test)]
mod tests;

use super::Result;
use generated::Action;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};

/// The controller must obtain these from the currently delivered report, never from HEAD or prose.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub task: String,
    pub report: String,
    pub commit: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    exists: bool,
    head: Option<String>,
    base: Option<String>,
    tested_head: Option<String>,
    tested_base: Option<String>,
    tested_merge: Option<String>,
    ci: Option<String>,
    conflict: bool,
    merged_commit: Option<String>,
    installed_commit: Option<String>,
    #[serde(default)]
    checkout: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    queue_policy_verified: bool,
    #[serde(default)]
    queue_state: Option<String>,
    #[serde(default)]
    merged_commit_checks_verified: bool,
    #[serde(default)]
    updated: bool,
    #[serde(default)]
    updating: bool,
    #[serde(default)]
    update_rejected: bool,
    #[serde(default)]
    merging: bool,
    #[serde(default, rename = "pull_id")]
    _pull_id: Option<String>,
    /// The exact head the independent review names. Carried through shipping, never a merge gate.
    #[serde(default)]
    review_commit: Option<String>,
    /// The review's receipt pointer, when the provider observed one. Missing is unknown downstream.
    #[serde(default)]
    review_receipt: Option<String>,
}

pub(crate) fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn bounded(command: Command, input: &[u8]) -> Result<Vec<u8>> {
    bounded_for(command, input, std::time::Duration::from_secs(2))
}
fn bounded_for(command: Command, input: &[u8], duration: std::time::Duration) -> Result<Vec<u8>> {
    bounded_mode(command, input, duration, true)
}
fn bounded_nested(
    command: Command,
    input: &[u8],
    duration: std::time::Duration,
) -> Result<Vec<u8>> {
    bounded_mode(command, input, duration, false)
}
fn bounded_mode(
    mut command: Command,
    input: &[u8],
    duration: std::time::Duration,
    group: bool,
) -> Result<Vec<u8>> {
    if group {
        command.process_group(0);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Err(error) if error.raw_os_error() == Some(26) => {
            std::thread::sleep(std::time::Duration::from_millis(25));
            command.spawn()?
        }
        result => result?,
    };
    let pid = rustix::process::Pid::from_raw(child.id() as i32).ok_or("invalid provider pid")?;
    let kill = || {
        if group {
            let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
        } else {
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
        }
    };
    if let Err(error) = child
        .stdin
        .take()
        .ok_or("provider stdin unavailable")?
        .write_all(input)
        && error.kind() != std::io::ErrorKind::BrokenPipe
    {
        kill();
        let _ = child.wait();
        return Err(error.into());
    }
    let mut stdout = child.stdout.take().ok_or("provider stdout unavailable")?;
    let flags = rustix::fs::fcntl_getfl(&stdout)?;
    rustix::fs::fcntl_setfl(&stdout, flags | rustix::fs::OFlags::NONBLOCK)?;
    let mut bytes = Vec::new();
    let until = std::time::Instant::now() + duration;
    loop {
        let mut buf = [0u8; 4096];
        match stdout.read(&mut buf) {
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => (),
            Err(error) => {
                kill();
                let _ = child.wait();
                return Err(error.into());
            }
        }
        if bytes.len() > 65536 {
            kill();
            let _ = child.wait();
            return Err("landing provider output exceeds limit".into());
        }
        if let Some(status) = child.try_wait()? {
            kill();
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        bytes.extend_from_slice(&buf[..n]);
                        if bytes.len() > 65536 {
                            return Err("landing provider output exceeds limit".into());
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(error) => return Err(error.into()),
                }
            }
            if !status.success() {
                return Err("landing provider failed; re-observe before retry".into());
            }
            return Ok(bytes);
        }
        if std::time::Instant::now() >= until {
            kill();
            let _ = child.wait();
            return Err("landing provider timed out; outcome unknown, re-observe".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn invoke(store: &Path, provider: &Path, request: &Value) -> Result<Value> {
    let seconds = std::env::var("AC_LANDING_PROVIDER_SECONDS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|n| (1..=60).contains(n))
        .unwrap_or(30);
    let mut command = if provider == Path::new("builtin:github") {
        let mut command = Command::new(std::env::current_exe()?);
        command.args(["workspace", "landing-github-provider"]);
        command
    } else {
        Command::new(provider)
    };
    command.env("AC_STORE", store);
    Ok(serde_json::from_slice(&bounded_for(
        command,
        &serde_json::to_vec(request)?,
        std::time::Duration::from_secs(seconds),
    )?)?)
}

/// Called only after the supervisor durably marked this report's enqueue as attempted.
pub fn send_enqueue(store: &Path, provider: &Path, work: &Work) -> Result<()> {
    let result = invoke(
        store,
        provider,
        &json!({"operation":"enqueue", "work":work, "expected_head":work.commit}),
    )?;
    if result != json!({"ok":true}) {
        return Err("Enqueue outcome unknown; retain fence and re-observe".into());
    }
    Ok(())
}

/// The durable report fence is already committed before this potentially slow local operation.
pub fn send_prepare(store: &Path, provider: &Path, work: &Work, merged: &str) -> Result<()> {
    if !oid(merged) {
        return Err("Invalid merged revision".into());
    }
    let result = invoke(
        store,
        provider,
        &json!({"operation":"prepare_install", "work":work, "merged_commit":merged}),
    )?;
    if result != json!({"ok":true}) {
        return Err("Checkout preparation outcome unknown; re-observe".into());
    }
    Ok(())
}

/// Execute at most one idempotent effect, serialized across every task in this store.
/// Retry is returned to the controller, which records the re-instruction once and wakes the task.
#[cfg(test)]
pub fn pass(
    store: &Path,
    provider: &Path,
    work: &Work,
    fence_commit: Option<&str>,
    queue_attempted: bool,
) -> Result<Value> {
    let response = observe(store, provider, work)?;
    pass_observed(
        store,
        provider,
        work,
        fence_commit,
        queue_attempted,
        response,
    )
}
pub fn observe(store: &Path, provider: &Path, work: &Work) -> Result<Value> {
    invoke(
        store,
        provider,
        &json!({"operation":"observe", "work":work}),
    )
}
pub fn pass_observed(
    store: &Path,
    provider: &Path,
    work: &Work,
    fence_commit: Option<&str>,
    queue_attempted: bool,
    response: Value,
) -> Result<Value> {
    if crate::journal::store::validate_key(&work.task).is_err()
        || crate::journal::store::validate_key(&work.report).is_err()
        || !oid(&work.commit)
    {
        return Err(
            "landing requires task, report, and an exact lowercase commit object ID".into(),
        );
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(store.join("landing.lock"))?;
    lock.try_lock()
        .map_err(|_| "another landing pass holds the store lock")?;
    let o: Observation = serde_json::from_value(response)?;
    if !o.exists
        && (o.head.is_some()
            || o.base.is_some()
            || o.tested_head.is_some()
            || o.tested_base.is_some()
            || o.tested_merge.is_some()
            || o.ci.is_some()
            || o.conflict
            || o.merged_commit.is_some()
            || o.installed_commit.is_some())
    {
        return Err("nonexistent pull request has contradictory observation".into());
    }
    if o.exists
        && (o.head.as_deref().is_none_or(|v| !oid(v))
            || (o.mode.as_deref() != Some("queue") && o.base.as_deref().is_none_or(|v| !oid(v))))
    {
        return Err("pull request head and base must be exact object IDs".into());
    }
    if o.tested_head.as_deref().is_some_and(|v| !oid(v))
        || o.tested_base.as_deref().is_some_and(|v| !oid(v))
        || o.tested_merge.as_deref().is_some_and(|v| !oid(v))
        || o.merged_commit.as_deref().is_some_and(|v| !oid(v))
        || o.installed_commit.as_deref().is_some_and(|v| !oid(v))
    {
        return Err("observed object ID is invalid".into());
    }
    if o.ci
        .as_deref()
        .is_some_and(|c| !matches!(c, "pending" | "success" | "failure" | "cancelled"))
    {
        return Err("unknown CI state".into());
    }
    if o.installed_commit.is_some()
        && (o.merged_commit.is_none() || o.installed_commit != o.merged_commit)
    {
        return Err("installed revision does not match the recorded merge".into());
    }
    if o.review_commit.as_deref().is_some_and(|v| !oid(v)) {
        return Err("observed review commit is invalid".into());
    }
    let matching = generated::head_matches(&work.commit, &o.head);
    let current = generated::current_test(
        &o.head,
        &o.base,
        &o.tested_head,
        &o.tested_base,
        &o.tested_merge,
    );
    let facts = generated::Facts {
        present: o.exists,
        matching: matching
            && generated::merge_proven(
                &o.ci,
                &o.head,
                &o.tested_head,
                &o.tested_base,
                &o.tested_merge,
                &o.merged_commit,
            ),
        failed: generated::ci_failure(o.conflict, current, &o.ci),
        tested: generated::ci_success(current, &o.ci),
        merged: o.merged_commit.is_some(),
        installed: o.installed_commit.is_some(),
    };
    if o.mode
        .as_deref()
        .is_some_and(|mode| mode != "queue" && mode != "sha")
    {
        return Err("Unknown landing provider mode".into());
    }
    let queue = o.mode.as_deref() == Some("queue");
    let sha = o.mode.as_deref() == Some("sha");
    let action = if sha {
        generated::sha_action(&generated::ShaFacts {
            present: o.exists,
            merged: o.merged_commit.is_some(),
            installed: o.installed_commit.is_some(),
            update_rejected: o.update_rejected,
            conflict: o.conflict,
            updated: o.updated,
            updating: o.updating,
            merging: o.merging,
            current,
            ci: o.ci.clone(),
        })
    } else if queue {
        generated::queue_action(
            &generated::QueueFacts {
                present: o.exists,
                policy: o.queue_policy_verified,
                matching,
                attempted: queue_attempted,
                merged: o.merged_commit.is_some(),
                verified: o.merged_commit_checks_verified,
                installed: o.installed_commit.is_some(),
            },
            &o.queue_state,
        )
    } else {
        generated::action(&facts)
    };
    if queue
        && generated::queue_unprotected(
            &o.queue_state,
            queue_attempted,
            fence_commit.is_some(),
            o.conflict,
        )
    {
        return Err("Queue activity was not initiated under this report's durable fence; reconcile it externally".into());
    }
    let operation = match action {
        Action::Open => Some("open"),
        Action::Merge => Some("merge"),
        Action::Install => Some("install"),
        Action::Wait | Action::Retry | Action::Done => None,
        Action::Enqueue => Some("enqueue"),
        Action::Update => Some("update"),
    };
    if matches!(operation, Some("merge" | "install" | "enqueue")) {
        let candidate = if operation == Some("merge") {
            o.tested_merge.as_deref()
        } else if operation == Some("enqueue") {
            Some(work.commit.as_str())
        } else {
            o.merged_commit.as_deref()
        };
        let candidate = candidate.ok_or("Missing fenced revision")?;
        if fence_commit != Some(candidate) {
            return Ok(
                json!({"action":"fence_install", "task":work.task, "report":work.report, "merged_commit":candidate}),
            );
        }
    }
    if operation == Some("enqueue") {
        return Ok(json!({"action":"reserve_enqueue", "task":work.task, "report":work.report}));
    }
    if operation == Some("install")
        && std::env::var("AC_LANDING_MANAGED_INSTALL").as_deref() == Ok("1")
    {
        let merged = o
            .merged_commit
            .as_deref()
            .ok_or("Missing merged revision")?;
        let Some(checkout) = o.checkout.as_deref() else {
            return Ok(
                json!({"action":"prepare_install", "task":work.task, "report":work.report, "merged_commit":merged, "queue":queue}),
            );
        };
        let reservation = store.join("landing-install.json");
        let systemd_run =
            std::env::var_os("AC_LANDING_SYSTEMD_RUN").unwrap_or_else(|| "systemd-run".into());
        let systemctl =
            std::env::var_os("AC_LANDING_SYSTEMCTL").unwrap_or_else(|| "systemctl".into());
        if !reservation.exists() {
            installer::launch(
                store,
                &work.report,
                Path::new(checkout),
                merged,
                &std::env::current_exe()?,
                Path::new(&systemd_run),
            )?;
        } else {
            let record: Value = serde_json::from_slice(&std::fs::read(&reservation)?)?;
            if record["report"] != work.report || record["commit"] != merged {
                return Err("An earlier install reservation requires reconciliation".into());
            }
            let state = installer::status(store, Path::new(&systemctl))?;
            if state["status"] == "installed" {
                if invoke(
                    store,
                    provider,
                    &json!({"operation":"confirm_install", "work":work, "merged_commit":merged}),
                )? != json!({"ok":true})
                {
                    return Err(
                        "Provider did not confirm the completed install; retry observation".into(),
                    );
                }
                std::fs::remove_file(&reservation)?;
                std::fs::File::open(store)?.sync_all()?;
            }
        }
    } else if let Some(operation) = operation {
        let request = json!({"operation":operation,"work":work,"expected_head":o.head,"expected_base":o.base,"tested_merge":o.tested_merge,"merged_commit":o.merged_commit});
        if invoke(store, provider, &request)? != json!({"ok":true}) {
            return Err(
                "landing provider did not confirm the operation; re-observe before retry".into(),
            );
        }
    }

    if matches!(action, Action::Done)
        && std::env::var("AC_LANDING_MANAGED_INSTALL").as_deref() == Ok("1")
    {
        let reservation = store.join("landing-install.json");
        if reservation.exists() {
            let record: Value = serde_json::from_slice(&std::fs::read(&reservation)?)?;
            if record["report"] == work.report
                && record["commit"].as_str() == o.merged_commit.as_deref()
            {
                std::fs::remove_file(reservation)?;
                std::fs::File::open(store)?.sync_all()?;
            }
        }
    }
    Ok(
        json!({"action":action, "task":work.task, "report":work.report, "merged":o.merged_commit.is_some(), "queue":queue || (sha && o.merging), "review_commit":o.review_commit, "review_receipt":o.review_receipt}),
    )
}
