//! GitHub identifies the review. The agent serving as main supplies its meaning.
use super::{Result, generated, github::GitHub};
use crate::storage::digest;
use serde_json::{Value, json};

#[derive(Debug)]
pub(super) struct ReviewPending;

impl std::fmt::Display for ReviewPending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("No complete Independent review for this head and base yet")
    }
}
impl std::error::Error for ReviewPending {}

pub(super) struct Receipt {
    pub evidence: Value,
}

pub(super) fn collect(gh: &GitHub, number: u64, head: &str, base: &str) -> Result<Receipt> {
    let items = gh.issue_comments(number)?;
    snapshot(gh.repository, number, head, base, &items, Some(gh))
}

// The reviewer sometimes renders both commit IDs as Markdown code spans.
fn revision(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix('`')
        .and_then(|s| s.strip_suffix('`'))
        .unwrap_or(value)
}

fn verdict_line(body: &str) -> Option<&str> {
    let mut v = body.lines().filter(|l| l.trim().starts_with("Verdict:"));
    let value = v.next()?.trim().strip_prefix("Verdict:")?.trim();
    (v.next().is_none() && matches!(value, "merge" | "changes")).then_some(value)
}

pub(super) fn snapshot(
    repo: &str,
    number: u64,
    head: &str,
    base: &str,
    items: &[Value],
    gate: Option<&GitHub<'_>>,
) -> Result<Receipt> {
    let missing = "Incomplete independent review record";
    let mut records = Vec::new();
    let mut selected = None;
    for item in items {
        let body = item["body"].as_str().ok_or(missing)?;
        let author = item["user"]["login"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(missing)?;
        let id = item["id"].as_u64().filter(|id| *id > 0).ok_or(missing)?;
        let mut lines = body.lines().peekable();
        lines.next_if_eq(&"Independent review · Ready");
        if lines
            .next()
            .and_then(|s| {
                s.strip_prefix("Reviewed head:")
                    .or_else(|| s.strip_prefix("Head:"))
            })
            .is_some_and(|h| revision(h).eq_ignore_ascii_case(head))
        {
            selected = (author == "spilist"
                && lines
                    .next()
                    .and_then(|s| s.strip_prefix("Base:"))
                    .map(revision)
                    == Some(base)
                && lines.any(|s| !s.trim().is_empty()))
            .then(|| {
                let posted = item["performed_via_github_app"]["id"] == 1_144_995
                    && item["created_at"].is_string()
                    && item["created_at"] == item["updated_at"];
                (id, digest(body.as_bytes()), posted.then_some(body))
            });
            records.clear();
        }
        // Include edits and every subsequent comment, without interpreting reply text.
        records.push(json!([id, author, item["updated_at"], body]));
    }
    let (id, review, chosen) = selected.ok_or(ReviewPending)?;
    let discussion = digest(&serde_json::to_vec(&records)?);
    let mut tail = (records.len() == 1)
        .then(|| chosen.and_then(verdict_line))
        .flatten()
        .map(|v| format!(", Verdict: {v}"));
    if let (Some(_), Some(gh)) = (&tail, gate) {
        for channel in ["reviews", "comments"] {
            let endpoint = format!(
                "repos/{}/pulls/{number}/{channel}?per_page=1",
                gh.repository
            );
            let rows = gh.projected(&endpoint, "map({id})", super::bounded::OUTPUT_LIMIT)?;
            let rows = rows.as_array().ok_or("Incomplete pull discussion")?;
            if !rows.is_empty() {
                tail = None;
                break;
            }
        }
    }
    let tail = tail.unwrap_or_default();
    Ok(Receipt {
        evidence: json!({
            "reference":format!("https://github.com/{repo}/pull/{number}#issuecomment-{id}"),
            "observation":format!("Reviewed head: {head}, Base: {base}, review SHA256 {review}, discussion SHA256 {discussion}{tail}")
        }),
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    internal_passes: Option<[String; 2]>,
    review: crate::journal::Evidence,
    verdict: String,
}

impl Decision {
    fn choice(self, original: bool, same: bool, internal: bool) -> Option<String> {
        let distinct = self.internal_passes.is_some_and(|[a, b]| {
            !a.trim().is_empty() && !b.trim().is_empty() && a.trim() != b.trim()
        });
        generated::review_current(original, same, internal, self.verdict == "pass", distinct)
            .then_some(self.verdict)
    }
}

fn latest<'a>(view: &'a Value, task: &str, report: &str) -> Option<&'a Value> {
    // Report-bound comments are in journal order. Never search past a superseding decision.
    view["comments"].as_array()?.iter().rev().find(|c| {
        generated::review_slot(
            c["thread"] == task,
            c["report"] == report,
            c["landing_review"] == true && c["main_at_write"] == true,
        )
    })
}

pub(super) fn decided(view: &Value, task: &str, report: &str) -> Option<u64> {
    let last = latest(view, task, report).filter(|c| c["amended"].is_null())?;
    let decision: Decision = serde_json::from_str(last["body"].as_str()?).ok()?;
    matches!(decision.verdict.as_str(), "pass" | "blocker").then(|| last["sequence"].as_u64())?
}

pub(super) fn judged(view: &Value, task: &str, report: &str) -> bool {
    latest(view, task, report).is_some()
}

pub(super) fn main_decided(view: &Value, task: &str, report: &str) -> bool {
    view["main_decisions"].as_array().map_or_else(
        || latest(view, task, report).is_some(),
        |rows| rows.iter().any(|r| r[0] == task && r[1] == report),
    )
}

fn facts(view: &Value, task: &str, report: &str) -> (bool, bool) {
    let routine = view["journal"]["tasks"]
        .as_array()
        .and_then(|ts| ts.iter().find(|t| t["id"] == task))
        .and_then(|t| t["reports"].as_array()?.iter().find(|r| r["id"] == report))
        .is_some_and(|r| super::serial::mode(r).as_deref() == Some("routine"));
    (routine, main_decided(view, task, report))
}

impl Receipt {
    pub(super) fn internal(&self) -> bool {
        self.evidence["observation"]
            .as_str()
            .is_some_and(|s| s.starts_with(super::absence::LABEL))
    }
    pub fn matches(&self, row: &Value) -> bool {
        self.evidence == *row
    }

    pub(super) fn names_external(&self, head: &str, base: &str) -> bool {
        let reference = self.evidence["reference"].as_str().unwrap_or_default();
        let prefix = format!("https://github.com/{}/pull/", super::manual::REPO);
        let reference_ok = reference
            .strip_prefix(&prefix)
            .and_then(|s| s.split_once("#issuecomment-"))
            .is_some_and(|(pr, id)| {
                pr.parse::<u64>().is_ok_and(|n| n > 0) && id.parse::<u64>().is_ok_and(|n| n > 0)
            });
        let prefix = format!("Reviewed head: {head}, Base: {base}, review SHA256 ");
        let digest = |s: &str| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        };
        reference_ok
            && self.evidence["observation"]
                .as_str()
                .and_then(|s| s.strip_prefix(&prefix))
                .and_then(|s| s.split(", Verdict: ").next())
                .and_then(|s| s.split_once(", discussion SHA256 "))
                .is_some_and(|(review, discussion)| digest(review) && digest(discussion))
    }

    pub(super) fn undecided(&self, view: &Value, task: &str, report: &str) -> bool {
        !latest(view, task, report)
            .and_then(|c| serde_json::from_str::<Decision>(c["body"].as_str()?).ok())
            .is_some_and(|decision| self.matches(&json!(&decision.review)))
    }

    pub(super) fn merged_verdict(&self, view: &Value, hold: &Value) -> (String, String) {
        let mut view = view.clone();
        if self.matches(&hold["review"]) {
            view["main_quiet_ms"] = json!(u64::MAX);
        }
        let name = |key: &str| hold[key].as_str().unwrap_or_default();
        self.verdict(&view, name("task"), name("report"))
    }

    pub fn verdict(&self, view: &Value, task: &str, report: &str) -> (String, String) {
        let latest = latest(view, task, report);
        let choice = latest.and_then(|c| {
            let decision: Decision = serde_json::from_str(c["body"].as_str()?).ok()?;
            let same = self.matches(&json!(&decision.review));
            decision.choice(c["amended"].is_null(), same, self.internal())
        });
        let evidence = &self.evidence;
        if generated::review_blocked(&choice) {
            (
                "blocker".into(),
                format!("Main blocked report {report} on {evidence}"),
            )
        } else if generated::review_passed(&choice) {
            (
                "pass".into(),
                format!("Main passed report {report} on {evidence}"),
            )
        } else {
            let conclusion = self.evidence["observation"]
                .as_str()
                .and_then(|s| s.rsplit_once(", Verdict: "))
                .map(|(_, tail)| tail)
                .filter(|t| matches!(*t, "merge" | "changes"));
            if let (Some(conclusion), Some(quiet)) = (conclusion, view["main_quiet_ms"].as_u64()) {
                let (r, d) = facts(view, task, report);
                let outcome = generated::external_verdict(quiet, r, d, true, conclusion == "merge");
                if outcome != generated::ExternalVerdict::Leave {
                    let changes = outcome == generated::ExternalVerdict::Changes;
                    let verdict = if changes { "blocker" } else { "pass" };
                    let label = if changes { "changes" } else { "merge" };
                    return (
                        verdict.into(),
                        format!(
                            "External review concluded Verdict: {label} for report {report} on {evidence}"
                        ),
                    );
                }
            }
            // The notice key hashes this detail. A restored discussion needs a new
            // notice after an intervening decision, but repeated polls replay it.
            let since = latest.and_then(|c| c["sequence"].as_u64());
            ("unknown".into(), self.request(task, report, since))
        }
    }

    pub(super) fn request(&self, task: &str, report: &str, since: Option<u64>) -> String {
        let instruction = if self.internal() {
            "Read two independent internal reviews of this integration. For pass include their distinct references as internal_passes per docs/Landing.md for"
        } else {
            "Read the review and replies, then record pass/blocker/unknown per docs/Landing.md for"
        };
        let since = since
            .map(|n| format!(" after review record {n}"))
            .unwrap_or_default();
        format!(
            "Main review required for {task} report {report}{since}. {instruction} {}",
            self.evidence
        )
    }
}

pub(in crate::workspace) fn subject(request: &str) -> Option<String> {
    let (about, evidence) = request.split_once(". ")?;
    let about = about.split(" after review record ").next()?;
    let (_, reference) = evidence.split_once(r#""reference":""#)?;
    Some(format!("{about} {}", reference.split(['#', '"']).next()?))
}

pub(in crate::workspace) fn answered(text: &str, report: &str, body: &str, original: bool) -> bool {
    let Ok(decision) = serde_json::from_str::<Decision>(body) else {
        return false;
    };
    let receipt = Receipt {
        evidence: json!(&decision.review),
    };
    let same = subject(text).is_some_and(|s| s.contains(&format!(" report {report} ")))
        && text.ends_with(&format!(" {}", receipt.evidence));
    generated::review_answered(&decision.choice(original, same, receipt.internal()))
}
