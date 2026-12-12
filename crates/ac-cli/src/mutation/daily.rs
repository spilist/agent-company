use super::{Result, output};
use crate::docs::{mutation_succeeded, publish_mutation};
use std::{env, fs, path::Path, process::Command};

fn suite(tree: &Path, out: &Path, publish: bool, ac: &Path) -> Result<(bool, bool, bool)> {
    if !Command::new("cargo")
        .args(["xtask", "formal"])
        .current_dir(tree)
        .status()?
        .success()
    {
        return Err("cargo xtask formal failed".into());
    }
    let run = tempfile::tempdir_in(out)?;
    let request = run.path().join("mutation-observe.json");
    let status = Command::new("cargo")
        .current_dir(tree)
        .args([
            "run",
            "--locked",
            "--quiet",
            "--bin",
            "ac",
            "--",
            "mutation",
            "run",
            "--check-clean",
            "--report",
        ])
        .arg(out.join("mutation-report.json"))
        .arg("--observe")
        .arg(&request)
        .status()?;
    let fresh = request.is_file();
    let current = out.join("mutation-observe.json");
    if fresh {
        fs::rename(request, &current)?;
    }
    let applied = if publish_mutation(publish, fresh) {
        Command::new(ac)
            .args(["workspace", "apply"])
            .arg(env::var("AC_WORKSPACE_ENDPOINT")?)
            .arg(env::var_os("AC_SESSION_CREDENTIAL").ok_or("missing session credential")?)
            .arg(current)
            .status()?
            .success()
    } else {
        true
    };
    Ok((status.success(), fresh, applied))
}

pub(super) fn run(args: &[String]) -> Result<bool> {
    let (out, flags) = args.split_first().ok_or(super::USAGE)?;
    let out = std::path::absolute(out)?;
    fs::create_dir_all(&out)?;
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| format!("/run/user/{}", rustix::process::getuid().as_raw()).into());
    let lock = fs::File::create(runtime.join("agent-company-mutation.lock"))?;
    lock.try_lock()?;
    let mut ac = env::current_exe()?;
    let mut publish = false;
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--ac" => ac = flags.next().ok_or(super::USAGE)?.into(),
            "--publish" => publish = true,
            _ => return Err(super::USAGE.into()),
        }
    }
    if publish {
        env::var("AC_WORKSPACE_ENDPOINT")?;
        env::var("AC_SESSION_CREDENTIAL")?;
    }
    let revision = if publish { "refs/heads/main" } else { "HEAD" };
    let slot: serde_json::Value = serde_json::from_slice(&output(Command::new(&ac).args([
        "slot",
        "claim",
        ".",
        "daily-mutation",
        "--ref",
        revision,
    ]))?)?;
    let token = slot["token"].as_str().ok_or("missing slot token")?;
    let result = slot["tree"]
        .as_str()
        .ok_or_else(|| "missing slot path".into())
        .and_then(|tree| suite(Path::new(tree), &out, publish, &ac));
    let released = Command::new(ac)
        .args(["slot", "release", token, "--discard"])
        .status()?
        .success();
    if !released {
        eprintln!("daily-mutation slot release failed")
    }
    let (runner_ok, fresh, applied) = result?;
    Ok(mutation_succeeded(runner_ok, fresh, applied, released))
}
