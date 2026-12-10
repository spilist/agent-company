//! Landing decisions use observations from an explicitly configured provider. No production
//! provider is supplied: the provider must atomically compare base and head during merge.
pub mod generated;
pub mod installer;
pub mod supervisor;
#[cfg(test)]
mod tests;

use super::Result;
use generated::{Action, Facts};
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
}

fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn invoke(provider: &Path, request: &Value) -> Result<Value> {
    let mut child = Command::new(provider)
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let pid = rustix::process::Pid::from_raw(child.id() as i32).ok_or("invalid provider pid")?;
    let kill = || {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    };
    let data = serde_json::to_vec(request)?;
    if let Err(error) = child
        .stdin
        .take()
        .ok_or("provider stdin unavailable")?
        .write_all(&data)
    {
        kill();
        let _ = child.wait();
        return Err(error.into());
    }
    let mut stdout = child.stdout.take().ok_or("provider stdout unavailable")?;
    let flags = rustix::fs::fcntl_getfl(&stdout)?;
    rustix::fs::fcntl_setfl(&stdout, flags | rustix::fs::OFlags::NONBLOCK)?;
    let mut bytes = Vec::new();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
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
            return Ok(serde_json::from_slice(&bytes)?);
        }
        if std::time::Instant::now() >= until {
            kill();
            let _ = child.wait();
            return Err("landing provider timed out; outcome unknown, re-observe".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Execute at most one idempotent effect, serialized across every task in this store.
/// Retry is returned to the controller, which records the re-instruction once and wakes the task.
pub fn pass(store: &Path, provider: &Path, work: &Work) -> Result<Value> {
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
    let response = invoke(provider, &json!({"operation":"observe", "work":work}))?;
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
        && (o.head.as_deref().is_none_or(|v| !oid(v)) || o.base.as_deref().is_none_or(|v| !oid(v)))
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
        .is_some_and(|c| !matches!(c, "pending" | "success" | "failure"))
    {
        return Err("unknown CI state".into());
    }
    if o.installed_commit.is_some()
        && (o.merged_commit.is_none() || o.installed_commit != o.merged_commit)
    {
        return Err("installed revision does not match the recorded merge".into());
    }
    let merge_proven = o.merged_commit.is_none()
        || (o.ci.as_deref() == Some("success")
            && o.tested_head == o.head
            && o.tested_base.is_some()
            && o.tested_merge == o.merged_commit);
    let current_test =
        o.tested_head == o.head && o.tested_base == o.base && o.tested_merge.is_some();
    let facts = Facts {
        present: o.exists,
        matching: o.head.as_deref() == Some(work.commit.as_str()) && merge_proven,
        failed: o.conflict || (current_test && o.ci.as_deref() == Some("failure")),
        tested: o.ci.as_deref() == Some("success") && current_test,
        merged: o.merged_commit.is_some(),
        installed: o.installed_commit.is_some(),
    };
    let action = generated::action(&facts);
    let operation = match action {
        Action::Open => Some("open"),
        Action::Merge => Some("merge"),
        Action::Install => Some("install"),
        Action::Wait | Action::Retry | Action::Done => None,
    };
    if operation == Some("install")
        && std::env::var("AC_LANDING_MANAGED_INSTALL").as_deref() == Ok("1")
    {
        let merged = o
            .merged_commit
            .as_deref()
            .ok_or("Missing merged revision")?;
        let checkout = o
            .checkout
            .as_deref()
            .ok_or("Provider must supply the exact merged checkout")?;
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
        if invoke(provider, &request)? != json!({"ok":true}) {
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
    Ok(json!({"action":action, "task":work.task, "report":work.report}))
}
