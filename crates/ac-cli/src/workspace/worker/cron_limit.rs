//! A CLI that refused a turn for its usage limit is skipped until the limit resets.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

/// Codex names no reset time the wake can read.
const UNDATED: u64 = 3600;

fn path(state: &Path, cli: &str) -> PathBuf {
    state.join(format!("cron-limit-{cli}"))
}

pub(super) fn limited(state: &Path, cli: &str, now: u64) -> bool {
    fs::read_to_string(path(state, cli))
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        .is_some_and(|until| now < until)
}

/// Read only the CLI's own events: tool output quoting a limit is nested inside other events.
fn refusal(line: &str, now: u64) -> Option<u64> {
    let event: Value = serde_json::from_str(line).ok()?;
    let message = match event["type"].as_str()? {
        "rate_limit_event" => {
            let info = &event["rate_limit_info"];
            return info["resetsAt"]
                .as_u64()
                .filter(|_| info["status"] == "rejected");
        }
        "turn.failed" => event["error"]["message"].as_str()?,
        "error" => event["message"].as_str()?,
        _ => return None,
    }
    .to_ascii_lowercase();
    [
        "usage limit reached",
        "usage limit exceeded",
        "hit your usage limit",
        "usage_limit_reached",
    ]
    .iter()
    .any(|sign| message.contains(sign))
    .then_some(now + UNDATED)
}

/// Remember a refusal found in a failed turn's log, and say until when.
pub(super) fn record(state: &Path, cli: &str, log: &Path) -> Option<u64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let until = BufReader::new(fs::File::open(log).ok()?)
        .split(b'\n')
        .map_while(Result::ok)
        .filter_map(|line| refusal(std::str::from_utf8(&line).ok()?, now))
        .max()?;
    fs::write(path(state, cli), until.to_string()).ok()?;
    Some(until)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_refused_cli_is_skipped_until_its_reset_and_quoted_text_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("log");
        let rejected = |status: &str| {
            json!({"type":"rate_limit_event","rate_limit_info":{"status":status,"resetsAt":u32::MAX}})
                .to_string()
        };
        let quoted = json!({"type":"user","message":"You've hit your usage limit."}).to_string();
        fs::write(&log, format!("{}\n{quoted}\n", rejected("allowed_warning"))).unwrap();
        assert_eq!(record(dir.path(), "claude", &log), None);
        fs::write(&log, rejected("rejected")).unwrap();
        assert_eq!(record(dir.path(), "claude", &log), Some(u32::MAX.into()));
        assert!(limited(dir.path(), "claude", 0));
        assert!(!limited(dir.path(), "claude", u32::MAX.into()));
        assert!(!limited(dir.path(), "codex", 0));
        for line in [
            json!({"type":"turn.failed","error":{"message":"You've hit your usage limit."}}),
            json!({"type":"error","message":"429 usage_limit_reached"}),
        ] {
            assert_eq!(refusal(&line.to_string(), 7), Some(7 + UNDATED), "{line}");
        }
        let busy = json!({"type":"error","message":"Selected model is at capacity."});
        assert_eq!(refusal(&busy.to_string(), 7), None);
    }
}
