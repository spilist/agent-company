use super::{Result, Work, generated, github::GitHub, manual::REPO};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::path::Path;

pub(super) fn recorded(db: &Connection, work: &Work) -> Result<Option<(Option<String>, u64)>> {
    let row: Option<(Option<String>, i64)> = db
        .query_row(
            "SELECT run, max(unixepoch('now') - coalesce(asked, 0), 0) FROM landing_rerun
             WHERE task=?1 AND report=?2 AND head=?3",
            params![work.task, work.report, work.commit],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(row.map(|(run, age)| (run, u64::try_from(age).unwrap_or(0))))
}

pub(super) fn record(db: &Connection, work: &Work, result: &Value) -> Result<Option<String>> {
    let id = result["run_id"].as_str();
    let run = id
        .zip(result["run_attempt"].as_u64())
        .map(|(id, attempt)| format!("{id}:{attempt}"));
    db.execute(
        "INSERT INTO landing_rerun(task,report,head,run,asked) VALUES(?1,?2,?3,?4,unixepoch('now'))
         ON CONFLICT(task) DO UPDATE SET report=excluded.report,head=excluded.head,run=excluded.run,asked=excluded.asked",
        params![work.task, work.report, work.commit, run],
    )?;
    Ok(run.and(id.map(str::to_owned)))
}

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

fn unseen(recorded: Recorded<'_>, ended: &Value) -> bool {
    let Some((Some(row), age)) = recorded else {
        return false;
    };
    let (id, asked) = row.split_once(':').unwrap_or((row, "0"));
    generated::rerun_asked(true, ended["run_id"] == id)
        && ended["run_attempt"]
            .as_u64()
            .is_some_and(|seen| generated::rerun_waits(seen, asked.parse().unwrap_or(0), age))
}

pub(super) fn owned(recorded: Recorded<'_>, work: &Work, facts: Value) -> Value {
    if !unseen(recorded, &facts["ended"]) {
        return facts;
    }
    serde_json::json!({"flight":true,"hold_reason":format!(
        "Queue report {} waits for its requested rerun before yielding", work.report)})
}

pub(super) fn withdrawn(db: &Connection, work: &Work, ended: &Value) -> Result<bool> {
    let row: Option<(Option<String>, i64)> = db
        .query_row(
            "SELECT run, max(unixepoch('now') - coalesce(asked, 0), 0) FROM landing_rerun
             WHERE task=?1 AND report=?2",
            params![work.task, work.report],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(row.is_some_and(|(run, age)| unseen(Some((run.as_deref(), age.unsigned_abs())), ended)))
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
    fn the_recorded_rerun_round_trips_and_an_unknown_attempt_is_no_request() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE landing_rerun(task TEXT PRIMARY KEY, report TEXT NOT NULL, head TEXT NOT NULL, run TEXT, asked INTEGER) STRICT;").unwrap();
        let work = Work {
            task: "t".into(),
            report: "r".into(),
            commit: "c".into(),
        };
        assert_eq!(recorded(&db, &work).unwrap(), None);
        let asked = record(&db, &work, &failed(Some("9"), Some(1))).unwrap();
        assert_eq!(asked.as_deref(), Some("9"));
        let row = recorded(&db, &work).unwrap().unwrap();
        assert_eq!(row.0.as_deref(), Some("9:1"));
        assert!(row.1 < 5);
        fn view(row: &(Option<String>, u64)) -> Recorded<'_> {
            Some((row.0.as_deref(), row.1))
        }
        assert_eq!(
            action(view(&row), &failed(Some("9"), Some(1))).0,
            Action::Wait
        );
        assert_eq!(
            action(view(&row), &failed(Some("9"), Some(2))),
            (Action::Retry, "9:1".into())
        );
        let other = Work {
            report: "r2".into(),
            ..work.clone()
        };
        assert_eq!(
            recorded(&db, &other).unwrap(),
            None,
            "another report has asked nothing"
        );
        assert_eq!(record(&db, &work, &failed(Some("9"), None)).unwrap(), None);
        let row = recorded(&db, &work).unwrap().unwrap();
        assert_eq!(row.0, None);
        assert_eq!(
            action(view(&row), &failed(Some("9"), Some(1))),
            (Action::Retry, "failed".into())
        );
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
