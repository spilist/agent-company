use super::{Result, dangling, generated, premortem};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Move {
    pub thread: String,
    pub by: String,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GoalCheck {
    pub state: &'static str,
    pub at: Option<String>,
    pub age_seconds: Option<u64>,
    pub watching: u64,
    pub stalled: u64,
    pub unrouted: u64,
    pub paused: u64,
    pub unconfirmed: u64,
    pub recovered: u64,
    pub acted: u64,
    pub unanswered: u64,
    pub oldest_since: Option<String>,
    pub moved: Option<Move>,
}

const LATE_AFTER: u64 = 1800;

fn unobserved(at: Option<String>, age: Option<u64>, uncertain: bool) -> GoalCheck {
    GoalCheck {
        state: if uncertain { "uncertain" } else { "unobserved" },
        at,
        age_seconds: age,
        watching: 0,
        stalled: 0,
        unrouted: 0,
        paused: 0,
        unconfirmed: 0,
        recovered: 0,
        acted: 0,
        unanswered: 0,
        oldest_since: None,
        moved: None,
    }
}

pub(super) fn read_goal(
    db: &Connection,
    sample: Option<&Value>,
    goal: &str,
    observed_at: &str,
    uncertain: bool,
) -> Result<GoalCheck> {
    let Some(sample) = sample else {
        return Ok(unobserved(None, None, uncertain));
    };
    let at = sample["at"].as_str().map(str::to_owned);
    let age = at
        .as_deref()
        .and_then(|at| {
            Some(
                crate::workspace::task_time::timestamp(observed_at)?
                    - crate::workspace::task_time::timestamp(at)?,
            )
        })
        .and_then(|d| u64::try_from(d.whole_seconds()).ok());
    if sample["goals"][goal].is_null() {
        return Ok(unobserved(at, age, uncertain));
    }
    let mut check = unobserved(at, age, uncertain);
    let mut seen = 0u64;
    let mut latest: Option<(String, String)> = None;
    for bucket in ["checks", "reports"] {
        for row in sample[bucket]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, v)| v)
        {
            if row["goal"] != goal {
                continue;
            }
            seen += 1;
            match row["state"].as_str().unwrap_or_default() {
                "watching" => check.watching += 1,
                "paused" => check.paused += 1,
                state => {
                    check.stalled += 1;
                    if state == "awaiting route" {
                        check.unrouted += 1;
                    }
                    if let Some(since) = row["since"].as_str()
                        && check.oldest_since.as_deref().is_none_or(|old| since < old)
                    {
                        check.oldest_since = Some(since.to_owned());
                    }
                    if row["latest_main_comment"].is_string() {
                        check.acted += 1;
                    } else {
                        check.unanswered += 1;
                    }
                }
            }
            let stalled_row = !matches!(row["state"].as_str(), Some("watching" | "paused"));
            if stalled_row && let Some(id) = row["latest_main_comment"].as_str() {
                let found: Option<(String, String, String)> = db
                    .query_row(
                        "SELECT thread,actor,recorded_at FROM workspace_comments WHERE id=?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .optional()?;
                if let Some((thread, by, at)) = found
                    && latest.as_ref().is_none_or(|(old, _)| at > *old)
                {
                    latest = Some((at.clone(), by.clone()));
                    check.moved = Some(Move { thread, by, at });
                }
            }
        }
    }
    let open = sample["goals"][goal]["open"]
        .as_object()
        .map_or(0, |o| o.len() as u64);
    check.unconfirmed = open.saturating_sub(seen);
    check.recovered = sample["departures"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, d)| {
            d["goal"] == goal && d["state"] == "assessed" && d["assessment"]["verdict"] == "accept"
        })
        .count() as u64;
    let stale = age.is_none_or(|a| a > generated::period() + LATE_AFTER);
    check.state = if uncertain {
        "uncertain"
    } else if stale {
        "stale"
    } else if check.stalled > 0 {
        "stalled"
    } else if check.unconfirmed > 0 {
        "unconfirmed"
    } else if check.watching > 0 {
        "watching"
    } else if check.paused > 0 {
        "paused"
    } else if check.recovered > 0 {
        "recovered"
    } else {
        "clear"
    };
    Ok(check)
}

pub(in crate::workspace) fn read(
    db: &Connection,
    observed_at: &str,
    goals: &[&str],
) -> Result<HashMap<String, GoalCheck>> {
    let sample = premortem::latest(db)?;
    let uncertain = dangling(db, premortem::DEVICE)?;
    goals
        .iter()
        .map(|id| {
            Ok((
                (*id).to_owned(),
                read_goal(db, sample.as_ref(), id, observed_at, uncertain)?,
            ))
        })
        .collect()
}

pub(in crate::workspace) fn reading_tag(db: &Connection) -> Result<String> {
    let now = time::OffsetDateTime::now_utc();
    let Ok(sample) = premortem::latest(db) else {
        return Ok(String::new());
    };
    let late = sample
        .as_ref()
        .and_then(|s| crate::workspace::task_time::timestamp(s["at"].as_str()?))
        .is_none_or(|at| {
            u64::try_from((now - at).whole_seconds())
                .is_ok_and(|a| a > generated::period() + LATE_AFTER)
        });
    Ok(format!(
        "{late}{}",
        dangling(db, premortem::DEVICE).unwrap_or(false)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_comments(id TEXT, thread TEXT, actor TEXT, recorded_at TEXT);",
        )
        .unwrap();
        db
    }
    const NOW: &str = "2026-12-19T12:00:00Z";

    fn sample() -> Value {
        json!({"at":"2026-12-19T10:00:00Z","goals":{"g":{"open":{"a":{},"b":{},"c":{}}},"quiet":{"open":{}}},
          "checks":{"s1":{"goal":"g","state":"outstanding","since":"2026-12-19T01:00:00Z","latest_main_comment":null},
                    "s2":{"goal":"g","state":"watching","since":"2026-12-19T09:00:00Z","latest_main_comment":null}},
          "reports":{}, "departures":{"r0":{"goal":"quiet","state":"assessed","assessment":{"verdict":"accept"}},"r1":{"goal":"g","state":"assessed","assessment":{"verdict":"reject"}}}})
    }

    #[test]
    fn a_goal_without_a_sample_is_never_clear() {
        let db = db();
        assert_eq!(
            read_goal(&db, None, "g", NOW, false).unwrap().state,
            "unobserved"
        );
        let s = sample();
        assert_eq!(
            read_goal(&db, Some(&s), "new", NOW, false).unwrap().state,
            "unobserved"
        );
    }

    #[test]
    fn a_stalled_item_is_not_hidden_by_a_watching_one_or_an_unconfirmed_one() {
        let db = db();
        let c = read_goal(&db, Some(&sample()), "g", NOW, false).unwrap();
        assert_eq!(
            (c.state, c.stalled, c.watching, c.unconfirmed, c.unanswered),
            ("stalled", 1, 1, 1, 1)
        );
        assert_eq!(c.oldest_since.as_deref(), Some("2026-12-19T01:00:00Z"));
    }

    #[test]
    fn a_missing_next_sample_or_a_dangling_run_overrides_the_last_good_one() {
        let db = db();
        let late = "2026-12-19T14:00:00Z";
        assert_eq!(
            read_goal(&db, Some(&sample()), "g", late, false)
                .unwrap()
                .state,
            "stale"
        );
        assert_eq!(
            read_goal(&db, Some(&sample()), "g", NOW, true)
                .unwrap()
                .state,
            "uncertain"
        );
        assert_eq!(
            read_goal(&db, None, "g", NOW, true).unwrap().state,
            "uncertain"
        );
    }

    #[test]
    fn an_answered_item_names_who_moved_and_a_departure_reads_as_recovery() {
        let db = db();
        db.execute(
            "INSERT INTO workspace_comments VALUES('m1','t','main','2026-12-19T09:30:00Z')",
            [],
        )
        .unwrap();
        let mut s = sample();
        s["checks"]["s1"]["latest_main_comment"] = json!("m1");
        let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
        assert_eq!((c.acted, c.unanswered), (1, 0));
        assert_eq!(c.moved.unwrap().by, "main");
        let q = read_goal(&db, Some(&s), "quiet", NOW, false).unwrap();
        assert_eq!((q.state, q.recovered), ("recovered", 1));
    }

    #[test]
    fn a_rejection_is_not_recovery_and_a_watched_item_reply_is_not_a_move() {
        let db = db();
        db.execute(
            "INSERT INTO workspace_comments VALUES('m2','t','main','2026-12-19T09:30:00Z')",
            [],
        )
        .unwrap();
        let mut s = sample();
        s["checks"]["s2"]["latest_main_comment"] = json!("m2");
        let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
        assert_eq!((c.recovered, c.moved, c.unanswered), (0, None, 1));
    }

    #[test]
    fn items_with_no_main_to_notify_are_counted_apart_from_noticed_ones() {
        let db = db();
        let mut s = sample();
        s["checks"]["s1"]["state"] = json!("awaiting route");
        let c = read_goal(&db, Some(&s), "g", NOW, false).unwrap();
        assert_eq!((c.stalled, c.unrouted), (1, 1));
    }
}
