use crate::workspace::{Result, types::Command};
use std::path::Path;

pub(super) fn load(file: &str) -> Result<serde_json::Value> {
    let mut request = serde_json::from_slice(&std::fs::read(file)?)?;
    fill(&mut request)?;
    Ok(serde_json::to_value(request)?)
}

fn fill(request: &mut crate::workspace::types::ClientRequest) -> Result<()> {
    let Command::Report {
        commit: Some(commit),
        gate: Some(gate),
        evidence,
        ..
    } = &mut request.command
    else {
        return Ok(());
    };
    if gate.status != crate::journal::GateStatus::Pass
        || !evidence.iter().any(|item| item.reference == "ac:queue")
    {
        return Ok(());
    }
    let root = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .ok_or("Cannot establish the verification environment: run `ac workspace apply` from the reported checkout")?;
    let git = |args: &[&str]| -> Result<String> {
        let out = std::process::Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()?;
        if !out.status.success() {
            return Err(format!("git {args:?} failed in {root}").into());
        }
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    };
    let head_tree = git(&["rev-parse", "HEAD^{tree}"])?;
    let commit_tree = git(&["rev-parse", "--verify", &format!("{commit}^{{tree}}")])
        .map_err(|_| format!("Reported commit {commit} is unavailable in {root}; run `ac workspace apply` from the reported checkout"))?;
    if head_tree != commit_tree {
        return Err(format!(
            "Reported commit {commit} is not the checked out HEAD tree in {root}; run `ac workspace apply` from the reported checkout so the current verification environment is observed"
        )
        .into());
    }
    let fresh = crate::workspace::verify_environment::observe(Path::new(&root)).descriptor();
    let marker = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .ok()
        .and_then(|common| {
            let name = head_tree.get(..2)?;
            std::fs::read_to_string(Path::new(&common).join("ac-verify/reuse").join(name)).ok()
        });
    let expected = marker
        .and_then(|text| produced(&text, &head_tree, &fresh))
        .unwrap_or(fresh);
    if let Some(supplied) = &gate.environment {
        if supplied != &expected {
            return Err("The supplied gate.environment does not match the current checkout environment; omit it or run from the reported environment".into());
        }
    } else {
        gate.environment = Some(expected);
    }
    Ok(())
}

/// This process's observation with the `env` digest that `cargo xtask verify` recorded for this
/// tree in the local reuse marker, when every other field the recorded scope binds still agrees.
/// Only `env` is taken on the producer's word: it digests the variables of the verifying process,
/// which Cargo and rustup start with settings (`RUSTUP_TOOLCHAIN`, Cargo's `[env]` table, a
/// wrapper's exports) that this process never sees.
fn produced(marker: &str, tree: &str, fresh: &str) -> Option<String> {
    use crate::workspace::verify_environment::{EnvironmentFields, Scope};
    let lines: Vec<&str> = marker.lines().collect();
    let [marked_tree, _, _, scope, descriptor] = lines[..] else {
        return None;
    };
    if marked_tree != tree {
        return None;
    }
    let scope = Scope::from_long(scope)?;
    let recorded = EnvironmentFields::parse(descriptor).ok()?;
    let fresh = EnvironmentFields::parse(fresh).ok()?;
    let expected = EnvironmentFields {
        env: recorded.env.clone(),
        ..fresh
    };
    expected
        .same_for(&recorded, scope)
        .then(|| expected.canonical())
}

#[cfg(test)]
#[path = "report_environment_tests.rs"]
mod tests;
