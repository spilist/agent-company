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

/// A pending external review is in-flight work: the queue keeps the publication lane for it.
pub(super) fn review_pending(error: &(dyn std::error::Error + 'static)) -> bool {
    error.downcast_ref::<ReviewPending>().is_some()
}

#[derive(Debug)]
pub(super) struct Blocker(pub String);

impl std::fmt::Display for Blocker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Blocker {}

pub(super) const LABEL: &str = "Internal review required after external silence";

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

fn verdict_key(line: &str) -> bool {
    line.trim()
        .split_once(':')
        .is_some_and(|(key, _)| key.trim_end().eq_ignore_ascii_case("Verdict"))
}

fn verdict_line(body: &str) -> Option<&str> {
    let mut v = body.lines().filter(|line| verdict_key(line));
    let line = v.next()?;
    if v.next().is_some() {
        return None;
    }
    let value = line.trim().strip_prefix("Verdict:")?.trim();
    matches!(value, "merge" | "changes").then_some(value)
}

fn review_text<'a>(early: Option<&str>, lines: impl Iterator<Item = &'a str>) -> bool {
    let mut found = false;
    if early.is_some_and(|verdict| verdict_line(verdict).is_none()) {
        return false;
    }
    let mut headers = true;
    for line in lines.map(str::trim) {
        if headers {
            let identity = line.split_once(':').is_some_and(|(key, _)| {
                ["base", "head", "reviewed head"]
                    .iter()
                    .any(|name| key.trim_end().eq_ignore_ascii_case(name))
            });
            if identity {
                return false;
            }
            if !verdict_key(line) {
                headers = false;
            }
        }
        if early.is_some() && verdict_key(line) {
            return false;
        }
        found |= !line.is_empty();
    }
    found
}

pub(super) fn quiet(gh: &GitHub, number: u64) -> Result<bool> {
    for channel in ["reviews", "comments"] {
        let endpoint = format!(
            "repos/{}/pulls/{number}/{channel}?per_page=1",
            gh.repository
        );
        let rows = gh.projected(&endpoint, "map({id})", super::runner::OUTPUT_LIMIT)?;
        if !rows
            .as_array()
            .ok_or("Incomplete pull discussion")?
            .is_empty()
        {
            return Ok(false);
        }
    }
    Ok(true)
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
            let early = lines.next_if(|line| line.starts_with("Verdict:"));
            let declared = early.and_then(verdict_line);
            selected = (author == "spilist"
                && lines
                    .next()
                    .and_then(|s| s.strip_prefix("Base:"))
                    .map(revision)
                    == Some(base)
                && review_text(early, lines))
            .then(|| {
                let posted = item["performed_via_github_app"]["id"] == 1_144_995
                    && item["created_at"].is_string()
                    && item["created_at"] == item["updated_at"];
                (
                    id,
                    digest(body.as_bytes()),
                    posted.then_some(body),
                    declared,
                )
            });
            records.clear();
        }
        // Include edits and every subsequent comment, without interpreting reply text.
        records.push(json!([id, author, item["updated_at"], body]));
    }
    let (id, review, chosen, declared) = selected.ok_or(ReviewPending)?;
    let discussion = digest(&serde_json::to_vec(&records)?);
    let mut tail = (records.len() == 1)
        .then(|| chosen.and_then(|body| declared.or_else(|| verdict_line(body))))
        .flatten()
        .map(|v| format!(", Verdict: {v}"));
    if let (Some(_), Some(gh)) = (&tail, gate)
        && !quiet(gh, number)?
    {
        tail = None;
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
        .is_some_and(|r| super::queue::mode_of(r).as_deref() == Some("routine"));
    (routine, main_decided(view, task, report))
}

impl Receipt {
    pub(super) fn internal(&self) -> bool {
        self.evidence["observation"]
            .as_str()
            .is_some_and(|s| s.starts_with(LABEL))
    }
    pub(super) fn matches(&self, row: &Value) -> bool {
        self.evidence == *row
    }

    pub(super) fn names_external(&self, head: &str, base: &str) -> bool {
        let reference = self.evidence["reference"].as_str().unwrap_or_default();
        let prefix = format!("https://github.com/{}/pull/", super::github_publish::REPO);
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

    // A supplementary receipt still needs a fresh main decision on both live reads.
    pub(super) fn renewed(&self, row: &Value, head: &str, base: &str) -> bool {
        let Some(rest) = row["observation"]
            .as_str()
            .and_then(|s| s.strip_prefix(&format!("Reviewed head: {head}, Base: ")))
        else {
            return false;
        };
        let sha256 = |s: &str| {
            s.split(',')
                .next()
                .is_some_and(|s| s.len() == 64 && super::oid(s))
        };
        self.evidence["reference"] == row["reference"]
            && rest
                .split_once(", review SHA256 ")
                .is_some_and(|(old, hashes)| {
                    super::oid(old)
                        && old != base
                        && hashes
                            .split_once(", discussion SHA256 ")
                            .is_some_and(|(body, discussion)| sha256(body) && sha256(discussion))
                })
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

    pub(super) fn verdict(&self, view: &Value, task: &str, report: &str) -> (String, String) {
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

#[derive(Eq, Hash, PartialEq)]
pub(super) struct RequestBinding {
    thread: String,
    pull: String,
    pub report: String,
    pub head: String,
    pub base: String,
}

fn observation_revisions(receipt: &Receipt) -> Option<(&str, &str)> {
    let observation = receipt.evidence["observation"].as_str()?;
    let prefix = format!("https://github.com/{}/pull/", super::github_publish::REPO);
    let reference = receipt.evidence["reference"]
        .as_str()?
        .strip_prefix(&prefix)?;
    let positive = |s: &str| s.parse::<u64>().is_ok_and(|n| n > 0 && n.to_string() == s);
    if let Some(rest) = observation.strip_prefix("Reviewed head: ") {
        let (head, rest) = rest.split_once(", Base: ")?;
        let (base, _) = rest.split_once(',')?;
        let (pull, comment) = reference.split_once("#issuecomment-")?;
        let verdict = rest.split_once(", Verdict: ").map(|(_, tail)| tail);
        return (positive(pull)
            && positive(comment)
            && matches!(verdict, None | Some("merge" | "changes"))
            && receipt.names_external(head, base))
        .then_some((head, base));
    }
    let rest = observation.strip_prefix(LABEL)?.strip_prefix(". Head ")?;
    let (head, rest) = rest.split_once(", base ")?;
    let (base, rest) = rest.split_once(", empty since ")?;
    let (since, scope) = rest.split_once(" ms UTC, scope ")?;
    (positive(reference)
        && since.parse::<u64>().ok()?.to_string() == since
        && scope.len() == 64
        && super::oid(scope))
    .then_some((head, base))
}

pub(super) fn request_binding(thread: &str, text: &str) -> Option<RequestBinding> {
    let (leading, _) = text.split_once(". ")?;
    let rest = leading.strip_prefix("Main review required for ")?;
    let (task, rest) = rest.split_once(" report ")?;
    if task != thread {
        return None;
    }
    let (report, since) = match rest.split_once(" after review record ") {
        Some((report, n)) => (report, Some(n.parse::<u64>().ok()?)),
        None => (rest, None),
    };
    if report.is_empty() || since == Some(0) {
        return None;
    }
    let (_, evidence) = text.split_once(" per docs/Landing.md for ")?;
    let evidence: crate::journal::Evidence = serde_json::from_str(evidence).ok()?;
    let receipt = Receipt {
        evidence: json!(evidence),
    };
    if receipt.request(task, report, since) != text {
        return None;
    }
    let (head, base) = observation_revisions(&receipt)?;
    if !super::oid(head) || !super::oid(base) {
        return None;
    }
    Some(RequestBinding {
        thread: thread.to_owned(),
        pull: receipt.evidence["reference"]
            .as_str()?
            .split('#')
            .next()?
            .to_owned(),
        report: report.to_owned(),
        head: head.to_owned(),
        base: base.to_owned(),
    })
}

pub(super) fn answered(thread: &str, text: &str, report: &str, body: &str, original: bool) -> bool {
    let Ok(decision) = serde_json::from_str::<Decision>(body) else {
        return false;
    };
    let receipt = Receipt {
        evidence: json!(&decision.review),
    };
    let same = request_binding(thread, text).is_some_and(|request| request.report == report)
        && text.ends_with(&format!(" {}", receipt.evidence));
    generated::review_answered(&decision.choice(original, same, receipt.internal()))
}
