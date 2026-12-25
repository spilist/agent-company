//! Only the serial queue may offer main an alternative after observed silence.
use super::{
    Result, Work,
    external::{self, Receipt, ReviewPending},
    generated,
    github::GitHub,
};
use crate::storage::digest;
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) const LABEL: &str = "Internal review required after external silence";

fn boot_id() -> Result<String> {
    if cfg!(target_os = "linux") {
        Ok(fs::read_to_string("/proc/sys/kernel/random/boot_id")?)
    } else if cfg!(target_os = "macos") {
        let out = Command::new("/usr/sbin/sysctl")
            .args(["-n", "kern.bootsessionuuid"])
            .output()?;
        if !out.status.success() {
            return Err("Could not read the boot identifier".into());
        }
        Ok(String::from_utf8(out.stdout)?)
    } else {
        Err("Boot identifier is not defined on this platform".into())
    }
}

fn sample(git: &Path, task: &str) -> std::path::PathBuf {
    git.join(format!("ac-review-wait-{}", digest(task.as_bytes())))
}

/// A rerun of Verify interrupts any earlier observation of silence.
pub(super) fn reset(git: &Path, task: &str) -> Result<()> {
    take(&sample(git, task)).map(drop)
}

pub(super) fn collect(
    gh: &GitHub,
    git: &Path,
    work: &Work,
    number: u64,
    head: &str,
    base: &str,
) -> Result<Receipt> {
    let path = sample(git, &work.task);
    // Remove before I/O. A failed read or interrupted survey cannot age a previous sample.
    let previous = take(&path)?;
    let items = gh.issue_comments(number)?;
    let receipt = (!items.is_empty())
        .then(|| external::snapshot(gh.repository, number, head, base, &items))
        .transpose()?;
    if receipt
        .as_ref()
        .is_some_and(|r| !r.evidence.to_string().contains("Verdict: "))
    {
        return Ok(receipt.unwrap());
    }
    let mut empty = true;
    for channel in ["reviews", "comments"] {
        let endpoint = format!(
            "repos/{}/pulls/{number}/{channel}?per_page=1",
            gh.repository
        );
        let rows = gh.projected(&endpoint, "map({id})", super::bounded::OUTPUT_LIMIT)?;
        empty = rows
            .as_array()
            .ok_or("Incomplete pull discussion")?
            .is_empty();
        if !empty {
            break;
        }
    }
    if let Some(mut receipt) = receipt {
        if !empty {
            let s = receipt.evidence["observation"].as_str().unwrap();
            receipt.evidence["observation"] = json!(s.split(", Verdict: ").next().unwrap());
        }
        return Ok(receipt);
    }
    let boot = boot_id()?;
    if boot.trim().is_empty() {
        return Err("Missing controller boot identifier".into());
    }
    let revision = json!([
        gh.repository,
        number,
        work.task,
        work.report,
        work.commit,
        head,
        base,
        boot.trim()
    ]);
    let utc = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let tick = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let tick = i64::try_from(std::time::Duration::try_from(tick)?.as_nanos())?;
    let (since, start) = observe(&path, &revision, &previous, empty, utc, tick)?;
    Ok(Receipt {
        evidence: json!({
            "reference":format!("https://github.com/{}/pull/{number}",gh.repository),
            "observation":format!("{LABEL}. Head {head}, base {base}, empty since {since} ms UTC, scope {}", digest(json!([revision, start]).to_string().as_bytes()))
        }),
    })
}

fn take(path: &Path) -> Result<Value> {
    match fs::read(path) {
        Ok(bytes) => {
            fs::remove_file(path)?;
            Ok(serde_json::from_slice(&bytes)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(e.into()),
    }
}

fn observe(
    path: &Path,
    revision: &Value,
    previous: &Value,
    empty: bool,
    utc: u64,
    tick: i64,
) -> Result<(u64, i64)> {
    let same = previous["revision"] == *revision;
    let (since, start) = previous["since"]
        .as_u64()
        .zip(previous["tick"].as_i64())
        .filter(|&(s, t)| generated::continue_silence(same, s <= utc, t <= tick))
        .unwrap_or((utc, tick));
    let elapsed = tick.abs_diff(start) / 1_000_000;
    if empty {
        let row = json!({"revision":revision,"since":since,"tick":start});
        let mut file = fs::File::create_new(path)?;
        serde_json::to_writer(&mut file, &row)?;
        file.sync_all()?;
    }
    if !generated::alternative_review(same, empty, elapsed) {
        return Err(ReviewPending.into());
    }
    Ok((since, start))
}

#[test]
fn a_wall_clock_jump_cannot_shorten_the_wait() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("wait");
    let first = json!(["head", "boot A"]);
    let prior = json!({"revision":first,"since":1,"tick":0});
    assert!(observe(&path, &first, &prior, true, 1_200_001, 1_000_000_000).is_err());
    let saved = take(&path).unwrap();
    assert_eq!(
        observe(&path, &first, &saved, true, 1_200_002, 1_200_000_000_000).unwrap(),
        (1, 0)
    );
    let saved = take(&path).unwrap();
    assert!(
        observe(
            &path,
            &json!(["head", "boot B"]),
            &saved,
            true,
            1_200_003,
            1_200_000_000_001
        )
        .is_err()
    );
}
