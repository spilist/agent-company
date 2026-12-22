//! Whether a parked decision still waits once main may have moved past its base.
use super::generated;
use crate::slots::line;
use serde_json::{Value, json};
use std::path::Path;

/// Where a parked check's integration base stands against the last fetched main.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Base {
    Current,
    /// Main moved past the base: it is a strict ancestor of the fetched main.
    Moved,
    /// No base, no fetched main, a rewound main or a Git failure. The wait is kept.
    Unknown,
}

/// A parked check as one pass reads it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Status {
    pub clear: bool,
    pub approved: bool,
    pub needs_main: bool,
    pub open_offer: bool,
    /// The check carries the verified review receipt of a current version.
    pub reviewed: bool,
    pub base: Base,
}

impl Status {
    /// Waiting for main's choice on the current base. One such report bounds re-entry.
    pub fn awaiting(&self) -> bool {
        !self.clear && self.needs_main && self.base == Base::Current
    }

    /// Whether the check still waits, given whether another report already awaits main's
    /// choice on the current base.
    pub fn parked(&self, other_awaiting: bool) -> bool {
        // A pre-upgrade check lacks the verified receipt. Resume preflight once on the
        // current base so a receipt and notice follow.
        if !self.clear && self.needs_main && !self.reviewed && self.base == Base::Current {
            return false;
        }
        generated::serial_parked(
            self.clear,
            self.needs_main,
            self.base == Base::Moved,
            other_awaiting,
        )
    }
}

/// A base other than main counts as moved only when local Git shows main descends from it.
pub(super) fn relation(repo: &Path, base: &str, main: &str) -> Base {
    if base == main {
        Base::Current
    } else if line(repo, &["merge-base", "--is-ancestor", base, main]).is_ok() {
        Base::Moved
    } else {
        Base::Unknown
    }
}

pub(super) fn bound(repo: &Path, binding: &Value, main: &str) -> super::Result<(String, bool)> {
    let base = binding["base"].as_str().unwrap_or(main).to_owned();
    match relation(repo, &base, main) {
        Base::Current => Ok((base, false)),
        Base::Moved => Ok((base, true)),
        Base::Unknown => Err(format!(
            "Main {main} does not descend from publication base {base}. Reconcile the publication"
        )
        .into()),
    }
}

pub(super) fn superseded(repo: &Path, base: &str, main: &str) -> super::Result<bool> {
    Ok(bound(repo, &json!({ "base": base }), main)?.1)
}

pub(super) fn unlisted(report: &str, base: &str) -> Value {
    json!({"flight":true,"hold_reason":format!("Queue report {report} held. Its confirmed PR on {base} is not listed. Reconcile it")})
}

pub(super) fn yielded(
    gh: &super::github::GitHub,
    work: &super::Work,
    number: u64,
    view: &Value,
    observed: Value,
) -> super::Result<Value> {
    let revision = |key: &str| observed[key].as_str().ok_or("Missing bound revision");
    let (base, head) = (revision("base")?, revision("head")?);
    let reason = format!(
        "Queue report {} yielded. Main moved past {base}",
        work.report
    );
    let mut facts = json!({"terminal_hold":true,"hold_reason":reason});
    match super::external::collect(gh, number, head, base) {
        Ok(review) => {
            let (verdict, detail) = review.verdict(view, &work.task, &work.report);
            if verdict == "blocker" {
                facts = json!({"review":"blocker",
                    "review_detail":format!("{detail}. Main has since moved past {base}")});
            }
        }
        Err(error) if super::manual::review_pending(&*error) => (),
        Err(error) => return Err(error),
    }
    facts["observed_publication"] = observed.clone();
    abandoned(gh, work, (base, head), false, facts)
}

pub(super) fn blocked(
    gh: &super::github::GitHub,
    work: &super::Work,
    (base, head): (&str, &str),
    detail: String,
) -> super::Result<Value> {
    let facts = json!({"review":"blocker","review_detail":detail});
    abandoned(gh, work, (base, head), false, facts)
}

pub(super) fn closed(
    gh: &super::github::GitHub,
    work: &super::Work,
    (base, head): (&str, &str),
    error: &dyn std::error::Error,
) -> super::Result<Value> {
    let facts = json!({"terminal_hold":true,"observed_publication":{"base":base,"head":head},
        "hold_reason":format!("Queue report {} held. {error}", work.report)});
    abandoned(gh, work, (base, head), true, facts)
}

pub(super) fn branch(report: &str, base: &str) -> super::Result<String> {
    let identity = crate::storage::digest(format!("{report}:{base}").as_bytes());
    super::github_publish::branch(&identity)
}

fn abandoned(
    gh: &super::github::GitHub,
    work: &super::Work,
    (base, head): (&str, &str),
    closed: bool,
    mut facts: Value,
) -> super::Result<Value> {
    match super::manual::stop(gh, &branch(&work.report, base)?, head)? {
        super::manual::Stop::Unlisted if !closed => Ok(json!({"flight":true,"hold_reason":format!(
            "Queue report {} waits for the Verify run of {head} before yielding", work.report)})),
        super::manual::Stop::Unlisted | super::manual::Stop::Cancelled => Ok(facts),
        super::manual::Stop::Ended(run) => {
            facts["ended"] = run;
            Ok(facts)
        }
    }
}

/// Whether a report other than `report` awaits main's choice on the current base. Without a
/// survey every other report is assumed to await, so nothing re-enters.
pub(super) fn other_awaiting(awaiting: Option<&[String]>, report: &str) -> bool {
    awaiting.is_none_or(|reports| reports.iter().any(|r| r != report))
}

/// Reports awaiting main's choice on the current base. A check whose state cannot be read counts
/// as awaiting, so an unknown never lets a second report re-enter.
pub(super) fn awaiting_of<'a, E>(
    statuses: impl Iterator<Item = (&'a String, Result<Option<Status>, E>)>,
) -> Vec<String> {
    statuses
        .filter(|(_, status)| match status {
            Ok(status) => status.is_some_and(|s| s.awaiting()),
            Err(_) => true,
        })
        .map(|(report, _)| report.clone())
        .collect()
}
