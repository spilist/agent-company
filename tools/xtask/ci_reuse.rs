use super::{
    Path, Result, Stdio, Value, changed, command, json, latest_verify, oid, recorded_pair,
    review_prose_only, successful_steps, verified_tree,
};

fn prior_base(
    head: &str,
    number: u64,
    current: u64,
    get: &impl Fn(&str) -> Result<Value>,
) -> Result<(u64, String)> {
    let runs = get(&format!(
        "actions/workflows/verify.yml/runs?head_sha={head}&event=pull_request&per_page=100"
    ))?;
    let (id, latest) = latest_verify(&runs, head, number, current)?;
    if latest["status"] != "completed" || latest["conclusion"] != "success" {
        return Err("Latest earlier run is not green".into());
    }
    let attempt = latest["run_attempt"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("Invalid Verify attempt")?;
    let jobs = get(&format!("actions/runs/{id}/jobs?per_page=100"))?;
    let steps = successful_steps(&jobs, "verify", id, attempt, head)?;
    verified_tree(steps, head).ok_or("Earlier run verified no tree")?;
    let (base, _) = recorded_pair(steps, number, head).ok_or("Earlier run has no receipt")?;
    Ok((id, base.to_owned()))
}

fn git_ok(dir: &Path, args: &[&str]) -> bool {
    command("git")
        .current_dir(dir)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub(super) fn base_move_reusable(dir: &Path, old: &str, new: &str, checkout: &str) -> bool {
    if !oid(old) || !oid(new) || !oid(checkout) {
        return false;
    }
    if old == new {
        return true;
    }
    if !git_ok(dir, &["merge-base", "--is-ancestor", old, new]) {
        return false;
    }
    let (Ok(moved), Ok(own)) = (changed(dir, old, new), changed(dir, new, checkout)) else {
        return false;
    };
    !moved.is_empty()
        && review_prose_only(&moved)
        && moved
            .iter()
            .all(|p| !own.contains(p) && git_ok(dir, &["cat-file", "-e", &format!("{new}:{p}")]))
}

pub(super) fn reuse(
    dir: &Path,
    (head, base, checkout): (&str, &str, &str),
    (number, current): (u64, u64),
    get: &impl Fn(&str) -> Result<Value>,
) -> Option<String> {
    let (run, old) = prior_base(head, number, current, get)
        .inspect_err(|e| eprintln!("No reusable pass ({e}). Running full CI."))
        .ok()?;
    if old != base
        && !git_ok(dir, &["cat-file", "-e", &format!("{old}^{{commit}}")])
        && !git_ok(
            dir,
            &[
                "fetch",
                "-q",
                "--no-tags",
                "--filter=blob:none",
                "--depth=2147483647",
                "origin",
                &old,
            ],
        )
    {
        eprintln!("Cannot fetch the earlier base {old}. Running full CI.");
        return None;
    }
    base_move_reusable(dir, &old, base, checkout).then(|| {
        format!(
            "Reusing the passing run {run} of head {head}: base moved {old} -> {base} by review prose only"
        )
    })
}

pub(super) fn apply_reuse(result: &mut Value) -> bool {
    let run = result["run"] == true && result["skip"] == false;
    if run {
        result["profile"] = json!("docs-only");
    }
    run
}
