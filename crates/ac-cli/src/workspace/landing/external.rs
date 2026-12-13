//! External independent-review comment parsing.
use super::generated;
use serde_json::Value;
use std::collections::BTreeMap;

/// One issue comment as fetched from GitHub in chronological order.
#[derive(Clone, Debug)]
pub struct Comment {
    pub body: String,
    pub author: String,
    created: Option<i64>,
    updated: Option<i64>,
}

/// Exact title the external reviewer puts in every gating review.
/// The Ready verdict is required; a Draft without it never gates.
pub const INDEPENDENT_REVIEW_MARKER: &str = "Independent review · Ready";
pub const REVIEWED_HEAD_PREFIX: &str = "Reviewed head:";
pub const BLOCKER_MARKER: &str = "**Blocker";

fn negated_context(body: &str, at: usize) -> bool {
    let after = body[at + BLOCKER_MARKER.len()..]
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '*' | ':' | '.'))
        .to_ascii_lowercase();
    matches!(after.as_str(), "none" | "none found" | "0")
}

fn count_blockers(review_body: &str) -> (usize, Vec<String>) {
    let mut count = 0usize;
    let mut samples = Vec::new();
    for line in review_body.lines() {
        let mut search_from = 0usize;
        while let Some(rel) = line[search_from..].find(BLOCKER_MARKER) {
            let at = search_from + rel;
            if negated_context(line, at) {
                search_from = at + BLOCKER_MARKER.len();
                continue;
            }
            count += 1;
            if samples.len() < 3 {
                let trimmed = line.trim();
                // Keep one line, bounded, without path leakage concerns: reviewer
                // bodies are external text, but we still bound length.
                let mut s = trimmed.chars().take(600).collect::<String>();
                if trimmed.chars().count() > 600 {
                    s.push('…');
                }
                samples.push(s);
            }
            search_from = at + BLOCKER_MARKER.len();
        }
    }
    (count, samples)
}

pub(super) struct Review {
    pub index: usize,
    pub blockers: usize,
    pub samples: Vec<String>,
    pub answers: BTreeMap<usize, String>,
}

impl Review {
    pub fn passed(&self) -> bool {
        generated::all_answered(self.blockers as u64, self.answers.len() as u64)
    }
}

pub(super) fn review_for(
    head: &str,
    base: Option<&str>,
    comments: &[Comment],
    author: &str,
) -> Option<Review> {
    let (index, review) = comments.iter().enumerate().rev().find(|(_, c)| {
        let mut lines = c.body.lines();
        lines.next() == Some(INDEPENDENT_REVIEW_MARKER)
            && lines
                .next()
                .and_then(|s| s.strip_prefix(REVIEWED_HEAD_PREFIX))
                .is_some_and(|h| h.trim().eq_ignore_ascii_case(head))
    })?;
    let base_line = review.body.lines().nth(2)?.strip_prefix("Base:")?.trim();
    if !super::oid(base_line)
        || base.is_some_and(|want| want != base_line)
        || !review.body.lines().skip(3).any(|s| !s.trim().is_empty())
    {
        return None;
    }
    let (blockers, samples) = count_blockers(&review.body);
    let mut answers = BTreeMap::new();
    for comment in &comments[index + 1..] {
        if !author_matches(&comment.author, author)
            || !matches!((comment.created, review.updated), (Some(posted), Some(edited)) if posted > edited)
        {
            continue;
        }
        for line in comment.body.lines() {
            let Some(text) = line.trim().strip_prefix("External answered:") else {
                continue;
            };
            let text = text.trim();
            let (number, reason) = if let Some(rest) = text.strip_prefix('#') {
                let Some((n, reason)) = rest.split_once(' ') else {
                    continue;
                };
                (n.parse().unwrap_or(0), reason)
            } else if blockers == 1 {
                (1, text)
            } else {
                continue;
            };
            if (1..=blockers).contains(&number)
                && reason.chars().filter(|c| c.is_alphanumeric()).count() >= 2
            {
                answers.insert(number, reason.to_owned());
            }
        }
    }
    Some(Review {
        index,
        blockers,
        samples,
        answers,
    })
}

pub fn author_matches(author: &str, pr_author: &str) -> bool {
    !pr_author.is_empty() && author.eq_ignore_ascii_case(pr_author)
}

/// Parse the external review verdict for `expected_head` from ordered comments.
///
/// Returns ("pass"|"blocker"|"unknown", human detail). Unknown covers: no
/// matching review yet, gh fetch/shape failure, Draft (no Ready), or base
/// Mismatch. Pass covers: no blocker on the reviewed head, or every blocker
/// discharged by a post-review "External answered:" from the PR author.
/// Blocker covers: blocker lines remain and no author answer follows.
///
/// The caller must combine this with the internal reviewer verdict (either
/// blocker → blocker, either unknown → unknown, both pass → pass) and must
/// never cache unknown. `expected_base` when present must match `Base:` in the
/// review; a different base is a different decision and is unknown.
pub fn external_verdict(
    expected_head: &str,
    expected_base: Option<&str>,
    comments: &[Comment],
    pr_author: &str,
) -> (String, String) {
    let want_short = expected_head.get(..7).unwrap_or(expected_head);
    let Some(review) = review_for(expected_head, expected_base, comments, pr_author) else {
        return (
            "unknown".into(),
            format!("No current independent review for {want_short}"),
        );
    };
    let blockers = review.blockers;
    if review.passed() {
        return (
            "pass".into(),
            format!(
                "External review passed for {want_short}, Blocker {blockers}, {} answered",
                review.answers.len()
            ),
        );
    }
    let samples = review.samples;
    let mut detail = format!(
        "외부 검토 blocker {want_short}, Blocker {blockers}, {} answered.",
        review.answers.len()
    );
    if !samples.is_empty() {
        detail.push(' ');
        detail.push_str(&samples[0]);
    }
    ("blocker".into(), detail)
}

/// Combine internal (AC_LANDING_REVIEW_CMD) and external verdicts into the single
/// review slot the Lean shaAction gates on. Either blocker wins; either unknown
/// holds the lane; both pass passes.
pub fn combine(internal: (String, String), external: (String, String)) -> (String, String) {
    let (iv, id) = internal;
    let (ev, ed) = external;
    if iv == "blocker" || ev == "blocker" {
        let detail = match (iv == "blocker", ev == "blocker") {
            (true, true) => format!("{id} / {ed}"),
            (true, false) => id,
            (false, true) => ed,
            (false, false) => unreachable!(),
        };
        return ("blocker".into(), detail);
    }
    if iv == "unknown" || ev == "unknown" {
        let detail = if id.is_empty() {
            ed
        } else if ed.is_empty() {
            id
        } else {
            format!("{id} / {ed}")
        };
        return ("unknown".into(), detail);
    }
    // Both pass: keep both bases visible.
    let detail = if id.is_empty() {
        ed
    } else if ed.is_empty() {
        id
    } else {
        format!("{id} / {ed}")
    };
    ("pass".into(), detail)
}

pub fn comments_from_api(comments: &[Value]) -> Vec<Comment> {
    comments
        .iter()
        .map(|c| Comment {
            body: c["body"].as_str().unwrap_or("").to_owned(),
            author: c["user"]["login"].as_str().unwrap_or("").to_owned(),
            created: c["created_at"]
                .as_str()
                .and_then(crate::workspace::task_time::seconds),
            updated: c["updated_at"]
                .as_str()
                .and_then(crate::workspace::task_time::seconds),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(body: &str, author: &str) -> Comment {
        Comment {
            body: body.to_owned(),
            author: author.to_owned(),
            created: Some(2),
            updated: Some(1),
        }
    }

    const HEAD: &str = "1111111111111111111111111111111111111111";
    const OTHER: &str = "2222222222222222222222222222222222222222";

    fn review(head: &str, extra: &str) -> String {
        format!(
            "Independent review · Ready\nReviewed head: {head}\nBase: 3333333333333333333333333333333333333333\n\n{extra}"
        )
    }
    #[allow(dead_code)]
    fn draft(head: &str) -> String {
        format!("Independent review\nReviewed head: {head}\n\nNo blocker.")
    }

    #[test]
    fn no_review_is_unknown() {
        let (v, _) = external_verdict(HEAD, None, &[], "spilist");
        assert_eq!(v, "unknown");
        let (v2, _) = external_verdict(
            HEAD,
            None,
            &[c(&review(OTHER, "No blocker."), "spilist")],
            "spilist",
        );
        assert_eq!(v2, "unknown");
    }

    #[test]
    fn blocker_without_answer_is_blocker() {
        let body = review(HEAD, "- **Blocker: something is wrong.** details");
        let (v, d) = external_verdict(HEAD, None, &[c(&body, "spilist")], "spilist");
        assert_eq!(v, "blocker");
        assert!(d.contains("Blocker 1"));
    }

    #[test]
    fn blocker_negation_is_not_counted() {
        let body = review(HEAD, "No blocker remains.\n- **Blocker: none found**");
        let (v, _) = external_verdict(HEAD, None, &[c(&body, "spilist")], "spilist");
        assert_eq!(v, "pass");
    }

    #[test]
    fn answer_after_review_by_author_passes() {
        let body = review(HEAD, "- **Blocker: x** bad");
        let comments = vec![
            c(&body, "spilist"),
            c("External answered: fixed by commit below", "spilist"),
        ];
        let (v, _) = external_verdict(HEAD, None, &comments, "spilist");
        assert_eq!(v, "pass");
    }

    #[test]
    fn answer_before_or_other_author_does_not_pass() {
        let body = review(HEAD, "- **Blocker: x** bad");
        // Answer before review does not discharge.
        let comments = vec![
            c("External answered: early", "spilist"),
            c(&body, "spilist"),
        ];
        let (v, _) = external_verdict(HEAD, None, &comments, "spilist");
        assert_eq!(v, "blocker");
        // Other author does not discharge.
        let comments = vec![c(&body, "spilist"), c("External answered: fixed", "other")];
        let (v2, _) = external_verdict(HEAD, None, &comments, "spilist");
        assert_eq!(v2, "blocker");
        // Empty answer does not discharge.
        let comments = vec![c(&body, "spilist"), c("External answered: .", "spilist")];
        let (v3, _) = external_verdict(HEAD, None, &comments, "spilist");
        assert_eq!(v3, "blocker");
    }

    #[test]
    fn every_blocker_needs_its_own_author_answer() {
        let body = review(
            HEAD,
            "**Blocker: no evidence**\n- **Blocker: missing check**",
        );
        let mut comments = vec![
            c(&body, "reviewer"),
            c("External answered: general reply", "owner"),
            c(
                "External answered: #1 first\nExternal answered: #1 again",
                "owner",
            ),
            c("External answered: #2 reply", "someone-else"),
        ];
        let check = |comments: &[Comment]| external_verdict(HEAD, None, comments, "owner").0;
        assert_eq!(check(&comments), "blocker");
        comments.push(c("External answered: #2 second", "owner"));
        assert_eq!(check(&comments), "pass");
        comments.push(c(&body, "reviewer"));
        assert_eq!(check(&comments), "blocker");
    }

    #[test]
    fn draft_without_ready_never_gates() {
        let body = format!("Independent review\nReviewed head: {HEAD}\n\n- **Blocker: x** bad");
        let (v, _) = external_verdict(HEAD, None, &[c(&body, "spilist")], "spilist");
        assert_eq!(v, "unknown");
    }

    #[test]
    fn short_head_is_not_exact() {
        let body = "Independent review\nReviewed head: 1111111\n\nNo blocker.".to_string();
        let (v, _) = external_verdict(HEAD, None, &[c(&body, "spilist")], "spilist");
        assert_eq!(v, "unknown");
    }
    #[test]
    fn base_mismatch_never_passes() {
        let body = review(HEAD, "No blocker.");
        let good = "3333333333333333333333333333333333333333";
        let (v, _) = external_verdict(HEAD, Some(good), &[c(&body, "spilist")], "spilist");
        assert_eq!(v, "pass");
        let (v2, _) = external_verdict(
            HEAD,
            Some("9999999999999999999999999999999999999999"),
            &[c(&body, "spilist")],
            "spilist",
        );
        assert_eq!(v2, "unknown");
        let body_no_base =
            format!("Independent review · Ready\nReviewed head: {HEAD}\n\nNo blocker.");
        let (v3, _) = external_verdict(HEAD, Some(good), &[c(&body_no_base, "spilist")], "spilist");
        assert_eq!(v3, "unknown");
    }

    #[test]
    fn combine_prefers_blocker_then_unknown() {
        assert_eq!(
            combine(("pass".into(), "a".into()), ("blocker".into(), "b".into())).0,
            "blocker"
        );
        assert_eq!(
            combine(("blocker".into(), "a".into()), ("pass".into(), "b".into())).0,
            "blocker"
        );
        assert_eq!(
            combine(("pass".into(), "a".into()), ("unknown".into(), "b".into())).0,
            "unknown"
        );
        assert_eq!(
            combine(("unknown".into(), "a".into()), ("pass".into(), "b".into())).0,
            "unknown"
        );
        assert_eq!(
            combine(("pass".into(), "a".into()), ("pass".into(), "b".into())).0,
            "pass"
        );
    }
}
