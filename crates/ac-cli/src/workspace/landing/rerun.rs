use super::{Result, generated, github::GitHub, manual::REPO};
use serde_json::Value;
use std::path::Path;

pub(super) type Recorded<'a> = Option<(Option<&'a str>, u64)>;

pub(super) fn failure(recorded: Recorded<'_>, facts: &Value) -> (generated::Failure, String) {
    let ci = facts["ci"].as_str().map(str::to_owned);
    let failed = generated::test_failure(&ci) || generated::infra_failure(&ci);
    let run = facts["run_id"].as_str();
    let fresh = (false, run.is_none(), "unavailable");
    let (pending, spent, why) = match recorded {
        None => fresh,
        Some((None, _)) => (false, true, "failed"),
        Some((Some(row), age)) => {
            let (id, attempt) = row.split_once(':').unwrap_or((row, "0"));
            if generated::rerun_asked(true, run == Some(id)) {
                let asked: u64 = attempt.parse().unwrap_or(0);
                let observed = facts["run_attempt"].as_u64();
                let waits = observed.is_some_and(|seen| generated::rerun_waits(seen, asked, age));
                let stale = observed.is_some_and(|seen| seen <= asked);
                (waits, !waits, if stale { "expired" } else { row })
            } else {
                fresh
            }
        }
    };
    (generated::failure(failed, pending, spent), why.into())
}

pub(super) fn request(run_id: &str) -> Result<()> {
    GitHub {
        repository: REPO,
        executable: Path::new("gh"),
    }
    .rerun(run_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use generated::{Action, Failure};
    use serde_json::json;

    fn failed(run: Option<&str>, attempt: Option<u64>) -> Value {
        let mut facts = json!({"ci":"failure"});
        if let Some(run) = run {
            facts["run_id"] = json!(run);
        }
        if let Some(attempt) = attempt {
            facts["run_attempt"] = json!(attempt);
        }
        facts
    }

    fn action(recorded: Recorded<'_>, facts: &Value) -> (Action, String) {
        let (failed, why) = failure(recorded, facts);
        let action = generated::serial_action(false, false, false, false, false, true, failed);
        (action, why)
    }

    #[test]
    fn a_failed_run_reruns_once_and_waits_out_its_own_stale_failure() {
        let first = failed(Some("9"), Some(1));
        let asked = Some((Some("9:1"), 60));
        assert_eq!(action(None, &first).0, Action::Rerun);
        assert_eq!(
            action(None, &failed(None, None)),
            (Action::Retry, "unavailable".into())
        );
        assert_eq!(action(asked, &first).0, Action::Wait);
        assert_eq!(action(Some((Some("9:1"), 1799)), &first).0, Action::Wait);
        assert_eq!(
            action(Some((Some("9:1"), 1800)), &first),
            (Action::Retry, "expired".into())
        );
        assert_eq!(
            action(asked, &failed(Some("9"), Some(2))),
            (Action::Retry, "9:1".into())
        );
        assert_eq!(
            action(Some((None, 0)), &first),
            (Action::Retry, "failed".into())
        );
        assert_eq!(action(asked, &failed(Some("9"), None)).0, Action::Retry);
        assert_eq!(action(None, &json!({"ci":"success"})).0, Action::Wait);
    }

    #[test]
    fn a_rebuilt_integration_gets_its_own_rerun() {
        let asked = Some((Some("9:1"), 60));
        assert_eq!(action(asked, &failed(Some("10"), Some(1))).0, Action::Rerun);
    }

    #[test]
    fn a_conflict_needs_the_worker_not_a_rerun() {
        let conflict = json!({"conflict":true,"ci":"failure","run_id":"9","run_attempt":1});
        let (failed, _) = failure(None, &conflict);
        assert_eq!(failed, Failure::Fresh);
        assert_eq!(
            generated::serial_action(false, false, false, true, false, true, failed),
            Action::Retry
        );
    }
}
