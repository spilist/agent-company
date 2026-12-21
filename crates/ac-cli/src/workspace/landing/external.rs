//! GitHub identifies the review. The agent serving as main supplies its meaning.
use super::{Result, generated, github::GitHub};
use crate::storage::digest;
use serde_json::{Value, json};

#[derive(Debug)]
pub(super) struct ReviewPending;

impl std::fmt::Display for ReviewPending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("No complete Independent review · Ready for this head and base yet")
    }
}
impl std::error::Error for ReviewPending {}

pub(super) struct Receipt {
    pub evidence: Value,
}

pub(super) fn collect(gh: &GitHub, number: u64, head: &str, base: &str) -> Result<Receipt> {
    let items = gh.issue_comments(number)?;
    snapshot(gh.repository, number, head, base, &items)
}

// The reviewer sometimes renders both commit IDs as Markdown code spans.
fn revision(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix('`')
        .and_then(|s| s.strip_suffix('`'))
        .unwrap_or(value)
}

pub(super) fn snapshot(
    repo: &str,
    number: u64,
    head: &str,
    base: &str,
    items: &[Value],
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
        let mut lines = body.lines();
        if lines.next() == Some("Independent review · Ready")
            && lines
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
            .then(|| (id, digest(body.as_bytes())));
            records.clear();
        }
        // Include edits and every subsequent comment, without interpreting reply text.
        records.push(json!([id, author, item["updated_at"], body]));
    }
    let (id, review) = selected.ok_or(ReviewPending)?;
    let discussion = digest(&serde_json::to_vec(&records)?);
    Ok(Receipt {
        evidence: json!({
            "reference":format!("https://github.com/{repo}/pull/{number}#issuecomment-{id}"),
            "observation":format!("Reviewed head: {head}, Base: {base}, review SHA256 {review}, discussion SHA256 {discussion}")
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
                .and_then(|s| s.split_once(", discussion SHA256 "))
                .is_some_and(|(review, discussion)| digest(review) && digest(discussion))
    }

    // Report-bound comments are in journal order. Never search past a superseding decision.
    fn latest<'a>(view: &'a Value, task: &str, report: &str) -> Option<&'a Value> {
        view["comments"].as_array()?.iter().rev().find(|c| {
            generated::review_slot(
                c["thread"] == task,
                c["report"] == report,
                c["landing_review"] == true && c["main_at_write"] == true,
            )
        })
    }

    pub(super) fn undecided(&self, view: &Value, task: &str, report: &str) -> bool {
        view["comments"].is_array() && Self::latest(view, task, report).is_none()
    }

    pub(super) fn renewed(&self, view: &Value, task: &str, report: &str, at: [&str; 2]) -> bool {
        let [head, base] = at;
        Self::latest(view, task, report).is_some_and(|c| {
            let Some(decision) = c["body"]
                .as_str()
                .and_then(|body| serde_json::from_str::<Decision>(body).ok())
            else {
                return false;
            };
            let named = Self {
                evidence: json!(&decision.review),
            };
            let choice = decision.choice(c["amended"].is_null(), true, false);
            named.evidence != self.evidence
                && named.names_external(head, base)
                && (generated::review_blocked(&choice) || generated::review_passed(&choice))
        })
    }

    pub fn verdict(&self, view: &Value, task: &str, report: &str) -> (String, String) {
        let latest = Self::latest(view, task, report);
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
            // The notice key hashes this detail. A restored discussion needs a new
            // notice after an intervening decision, but repeated polls replay it.
            let since = latest.and_then(|c| c["sequence"].as_u64());
            ("unknown".into(), self.request(task, report, since))
        }
    }

    fn request(&self, task: &str, report: &str, since: Option<u64>) -> String {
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

// Recreate the exact request from the decision, never parse a controller message.
// A new discussion or a restored receipt after another decision has its own request.
pub(in crate::workspace) fn answered(
    text: &str,
    task: &str,
    report: &str,
    since: Option<u64>,
    body: &str,
    original: bool,
) -> bool {
    let Ok(decision) = serde_json::from_str::<Decision>(body) else {
        return false;
    };
    let receipt = Receipt {
        evidence: json!(&decision.review),
    };
    let same = text == receipt.request(task, report, since);
    generated::review_answered(&decision.choice(original, same, receipt.internal()))
}

/// Combine internal (AC_LANDING_REVIEW_CMD) and external verdicts into the single
/// review slot the Lean shaAction gates on. The verdict is Lean `combineReview`: either
/// blocker wins, either unknown holds the lane, both pass passes. A blocker's detail names only
/// the blocking side, so a repair carries the reason that blocked it.
pub fn combine(internal: (String, String), external: (String, String)) -> (String, String) {
    let verdict = generated::combine_review(&Some(internal.0.clone()), &Some(external.0.clone()))
        .unwrap_or_else(|| "unknown".into());
    let sides = [internal, external];
    let detail = sides
        .iter()
        .filter(|(v, d)| !d.is_empty() && (verdict != "blocker" || v == "blocker"))
        .map(|(_, d)| d.as_str())
        .collect::<Vec<_>>()
        .join(" / ");
    (verdict, detail)
}
