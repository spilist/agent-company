//! External independent-review comment parsing.
//!
//! The external reviewer posts a plain issue comment whose exact head is carried
//! by "Reviewed head: <40hex>" and whose findings are lines containing
//! "**Blocker" (negations excluded). An author with "External answered: ..."
//! after the review discharges the blockers. All parsing is handwritten
//! observation: Lean keeps only the pass/blocker/unknown decision via the
//! existing review slot (see Landing.lean shaAction).
use serde_json::Value;

/// One issue comment as fetched from GitHub in chronological order.
#[derive(Clone, Debug)]
pub struct Comment {
    pub body: String,
    pub author: String,
}

/// Exact title the external reviewer puts in every gating review.
/// The Ready verdict is required; a Draft without it never gates.
pub const INDEPENDENT_REVIEW_MARKER: &str = "Independent review · Ready";
pub const REVIEWED_HEAD_PREFIX: &str = "Reviewed head:";
pub const BLOCKER_MARKER: &str = "**Blocker";

fn reviewed_head_of(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let prefix = REVIEWED_HEAD_PREFIX.to_ascii_lowercase();
    let at = lower.find(&prefix)?;
    let rest = &body[at + prefix.len()..];
    let rest = rest
        .strip_prefix(|c: char| c.is_whitespace())
        .unwrap_or(rest);
    let mut hex = String::new();
    for c in rest.chars() {
        if c.is_ascii_hexdigit() {
            hex.push(c);
        } else {
            break;
        }
    }
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_ascii_lowercase())
}

fn head_matches(reviewed: &str, expected: &str) -> bool {
    // Exact head only: truncated Reviewed head must not pass for the full head.
    reviewed.eq_ignore_ascii_case(expected)
}

fn reviewed_base_of(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let prefix = "base:";
    let at = lower.find(prefix)?;
    let rest = &body[at + prefix.len()..];
    let rest = rest
        .strip_prefix(|c: char| c.is_whitespace())
        .unwrap_or(rest);
    let mut hex = String::new();
    for c in rest.chars() {
        if c.is_ascii_hexdigit() {
            hex.push(c);
        } else {
            break;
        }
    }
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_ascii_lowercase())
}

fn negated_context(body: &str, at: usize) -> bool {
    let start = at.saturating_sub(20);
    let before = &body[start..at].to_ascii_lowercase();
    // Narrow phrase negations only.
    for pat in [
        "no blocker",
        "without blocker",
        "zero blocker",
        "not a blocker",
    ] {
        if before.contains(pat) {
            return true;
        }
    }
    let after = body[at + BLOCKER_MARKER.len()..].to_ascii_lowercase();
    let after = after
        .strip_prefix(|c: char| c.is_whitespace() || c == '*')
        .unwrap_or(&after);
    let after = after.strip_prefix(':').unwrap_or(after);
    let after = after
        .strip_prefix(|c: char| c.is_whitespace())
        .unwrap_or(after);
    after.starts_with("none")
        || after.starts_with("0")
        || after.starts_with("no ")
        || after.starts_with("no:")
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

fn is_answer(body: &str) -> bool {
    // A line whose trimmed form starts with "External answered:" (any case)
    // and carries at least 2 meaningful characters after the colon.
    let lower = body.to_ascii_lowercase();
    let marker = "external answered:";
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(marker) {
        let at = search_from + rel;
        let line_start = body[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let line_end = body[at..].find('\n').map(|i| at + i).unwrap_or(body.len());
        // Only accept when marker is at line start (allow leading whitespace).
        let prefix = &body[line_start..at];
        if prefix.trim().is_empty() {
            let tail = &body[at + marker.len()..line_end];
            let meaningful = tail
                .chars()
                .filter(|c| *c != '.' && !c.is_whitespace())
                .count();
            if meaningful >= 2 {
                return true;
            }
        }
        search_from = at + marker.len();
    }
    false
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
    // Find the latest comment that names Independent review + Reviewed head
    // for this head. Any other head's review is stale for this head.
    let mut review_idx: Option<usize> = None;
    for (i, comment) in comments.iter().enumerate().rev() {
        if !comment.body.contains(INDEPENDENT_REVIEW_MARKER) {
            continue;
        }
        if let Some(reviewed) = reviewed_head_of(&comment.body)
            && head_matches(&reviewed, expected_head)
        {
            review_idx = Some(i);
            break;
        }
    }
    let Some(idx) = review_idx else {
        return (
            "unknown".into(),
            format!(
                "외부 검토 없음: head {want_short}에 대한 ‘Independent review’가 아직 없음 (대기)"
            ),
        );
    };
    let review_body = &comments[idx].body;
    if let Some(want_base) = expected_base
        && (reviewed_base_of(review_body).is_none_or(|got| !got.eq_ignore_ascii_case(want_base)))
    {
        return (
            "unknown".into(),
            format!("외부 검토 없음: head {want_short}의 Base가 다름 (대기)"),
        );
    }
    let (blockers, samples) = count_blockers(review_body);
    if blockers == 0 {
        return (
            "pass".into(),
            format!("외부 검토 pass: head {want_short} Blocker 0"),
        );
    }
    // Answered only by the PR author after the review, so the reviewer's own
    // comment never discharges itself.
    let answered = comments[idx + 1..]
        .iter()
        .any(|c| is_answer(&c.body) && author_matches(&c.author, pr_author));
    if answered {
        return (
            "pass".into(),
            format!("외부 검토 blocker 답함: head {want_short} Blocker {blockers}건, 답변 확인"),
        );
    }
    let mut detail =
        format!("외부 검토 blocker: head {want_short} Blocker {blockers}건, 답변 없음.");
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
