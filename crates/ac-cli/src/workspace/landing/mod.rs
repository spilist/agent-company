//! Landing uses an explicitly configured provider. The ac queue requires a single main writer.
mod absence;
mod arrival;
mod block;
mod bounded;
pub(super) mod checks;
mod evidence;
pub mod external;
pub mod generated;
pub(crate) mod github;
pub mod github_provider;
mod github_publish;
mod handoff;
pub mod installer;
pub(super) mod manual;
pub(super) mod notice;
pub mod repair;
mod rerun;
pub(super) mod retire;
#[cfg(test)]
mod review_tests;
pub(super) mod screens;
pub(super) mod serial;
pub(crate) mod share;
mod stale;
pub(super) mod step;
pub mod supervisor;
#[cfg(test)]
mod tests;
#[cfg(not(target_os = "linux"))]
pub(in crate::workspace) use bounded::stop_child_now;
pub(in crate::workspace) use bounded::{BoundedTail, key_text, stop_child, stop_owned_group};
pub(crate) use bounded::{
    bounded, bounded_diagnostic_for, bounded_for, bounded_nested, bounded_nested_limit,
};

use super::Result;
use generated::Action;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs::OpenOptions, path::Path, process::Command};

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
#[allow(dead_code)]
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
    merging: bool,
    #[serde(default, rename = "pull_id")]
    _pull_id: Option<String>,
    #[serde(default)]
    main_ci: Option<String>,
    #[serde(default)]
    run_id: Option<String>,
    #[serde(default)]
    failed_jobs: Vec<String>,
    #[serde(default)]
    review: Option<String>,
    #[serde(default)]
    review_detail: Option<String>,
    review_request: Option<String>,
    #[serde(default)]
    already_failing: bool,
    #[serde(default)]
    main_head: Option<String>,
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

pub(crate) fn queue_blocked(check: &Value) -> bool {
    block::parked(check)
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
) -> Result<Value> {
    let response = observe(store, provider, work)?;
    pass_observed(store, provider, work, fence_commit, false, response)
}
pub fn observe(store: &Path, provider: &Path, work: &Work) -> Result<Value> {
    invoke(
        store,
        provider,
        &json!({"operation":"observe", "work":work}),
    )
}
/// Main-only state for the red-main board reading. Only the built-in GitHub
/// provider implements it; other providers leave the board to their own observe.
pub fn observe_main(store: &Path, provider: &Path) -> Result<Value> {
    invoke(store, provider, &json!({"operation":"main_state"}))
}
struct LandingLock(std::fs::File);

impl Drop for LandingLock {
    fn drop(&mut self) {
        // A concurrent fork can retain the open file description until exec.
        // End this pass's lock even while that duplicate remains open.
        let _ = self.0.unlock();
    }
}

fn lock_file(store: &Path) -> Result<std::fs::File> {
    Ok(OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(store.join("landing.lock"))?)
}

fn lock(store: &Path) -> Result<LandingLock> {
    let lock = lock_file(store)?;
    lock.try_lock()
        .map_err(|_| "another landing pass holds the store lock")?;
    Ok(LandingLock(lock))
}

pub fn pass_observed(
    store: &Path,
    provider: &Path,
    work: &Work,
    fence_commit: Option<&str>,
    rerun_attempted: bool,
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
    let _lock = lock(store)?;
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
        && !generated::infra_failure(&o.ci)
    {
        return Err("unknown CI state".into());
    }
    if o.main_ci
        .as_deref()
        .is_some_and(|c| !matches!(c, "pending" | "success" | "failure" | "cancelled"))
    {
        return Err("unknown main CI state".into());
    }
    if o.review
        .as_deref()
        .is_some_and(|c| !matches!(c, "pass" | "blocker" | "unknown"))
    {
        return Err("unknown review state".into());
    }
    if o.installed_commit.is_some()
        && (o.merged_commit.is_none() || o.installed_commit != o.merged_commit)
    {
        return Err("installed revision does not match the recorded merge".into());
    }
    if o.review_commit.as_deref().is_some_and(|v| !oid(v)) {
        return Err("observed review commit is invalid".into());
    }
    if o.mode.as_deref() != Some("sha") {
        return Err("Unknown landing provider mode".into());
    }
    let current = generated::head_matches(&work.commit, &o.head)
        && generated::current_test(
            &o.head,
            &o.base,
            &o.tested_head,
            &o.tested_base,
            &o.tested_merge,
        );
    let action = generated::sha_action(&generated::ShaFacts {
        present: o.exists,
        merged: o.merged_commit.is_some(),
        installed: o.installed_commit.is_some(),
        merging: o.merging,
        conflict: o.conflict,
        current,
        main_red: generated::main_red(&o.main_ci),
        rerun_attempted,
        review_blocked: generated::review_blocked(&o.review),
        review_passed: generated::review_passed(&o.review),
        already_failing: o.already_failing,
        ci: o.ci.clone(),
    });
    let operation = match action {
        Action::Open => Some("open"),
        Action::Merge => Some("merge"),
        Action::Install => Some("install"),
        Action::Wait | Action::Retry | Action::Done => None,
        Action::Rerun => Some("rerun"),
    };
    if matches!(operation, Some("merge" | "install")) {
        let candidate = if operation == Some("merge") {
            o.tested_merge.as_deref()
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
    let mut install_notices = Value::Null;
    if operation == Some("install")
        && std::env::var("AC_LANDING_MANAGED_INSTALL").as_deref() == Ok("1")
    {
        let merged = o
            .merged_commit
            .as_deref()
            .ok_or("Missing merged revision")?;
        let Some(checkout) = o.checkout.as_deref() else {
            return Ok(
                json!({"action":"prepare_install", "task":work.task, "report":work.report, "merged_commit":merged}),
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
                return Ok(
                    json!({"action":"wait", "task":work.task, "report":work.report, "merged":true}),
                );
            }
            let state = installer::supervise(store, Path::new(&systemctl))?;
            install_notices = installer::notices(store, work, merged, &state)?;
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
        json!({"action":action, "task":work.task, "report":work.report, "merged":o.merged_commit.is_some(), "queue":o.merging, "review_commit":o.review_commit, "review_receipt":o.review_receipt,
        "install_notices":install_notices}),
    )
}
