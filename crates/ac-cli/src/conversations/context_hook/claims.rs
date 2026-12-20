//! Earlier assistant statements that claim finished work, so a returning reader looks before re-proposing it.

const BUDGET: usize = 1600;
const SHOWN: usize = 5;
const EXCERPT: usize = 240;
const MARKERS: [&str; 14] = [
    "verified", "observed", "measured", "passed", "failed", "result", "ran ", "tested", "확인",
    "실험", "결과", "통과", "실패", "측정",
];

#[derive(Debug, Default, PartialEq)]
pub(super) struct Claims {
    /// Selected excerpts, oldest first.
    pub shown: Vec<String>,
    /// Assistant messages in the window before the last reply.
    pub window: usize,
    /// Claiming messages left out for the cap.
    pub omitted: usize,
    /// Claiming messages not printed because they look like they hold a credential.
    pub withheld: usize,
}

/// A credential-looking message is counted and never printed, because a pattern list cannot redact unknown formats.
fn looks_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    let assigned = |w: &str| {
        lower.match_indices(w).any(|(i, _)| {
            lower[i + w.len()..]
                .trim_start_matches(['"', '\'', ' '])
                .starts_with([':', '=', '+'])
        })
    };
    let words = [
        "token",
        "secret",
        "password",
        "passwd",
        "api_key",
        "apikey",
        "authorization",
        "bearer",
    ];
    words.iter().any(|w| assigned(w))
        || lower.contains("sk-")
        || lower.contains("ghp_")
        || lower.contains("-----begin")
        || text
            .split(|c: char| !(c.is_ascii_alphanumeric() || "+=-_".contains(c)))
            .any(|run| run.len() >= 32 && run.chars().any(|c| c.is_ascii_digit()))
}

pub(super) fn select(earlier: &[String]) -> Claims {
    let claiming: Vec<&String> = earlier
        .iter()
        .filter(|text| {
            let lower = text.to_lowercase();
            MARKERS.iter().any(|m| lower.contains(m))
        })
        .collect();
    let printable: Vec<&&String> = claiming.iter().filter(|t| !looks_secret(t)).collect();
    let withheld = claiming.len() - printable.len();
    let skipped = printable.len().saturating_sub(SHOWN);
    let shown = printable[skipped..]
        .iter()
        .map(|text| {
            let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let cut: String = line.chars().take(EXCERPT).collect();
            if cut.len() < line.len() {
                format!("{cut} [truncated]")
            } else {
                cut
            }
        })
        .collect();
    Claims {
        shown,
        window: earlier.len(),
        omitted: skipped,
        withheld,
    }
}

pub(super) fn render(claims: &Claims) -> String {
    if claims.window == 0 {
        return String::new();
    }
    let mut out = format!(
        "Earlier assistant statements in the observed window: {} before the last reply; anything older than the window is not visible, so earlier work may exist: search before proposing an experiment as new. Results left only in tool output, and results with no statement, are not observable here; check the task's reports and comments (ac workspace task) for evidence, scope and owner.\n",
        claims.window
    );
    let lines: Vec<String> = claims
        .shown
        .iter()
        .map(|text| format!("Claim in the source (not verified, not evidence): {text}\n"))
        .collect();
    let mut room = BUDGET.saturating_sub(out.len());
    let mut kept = 0;
    for line in lines.iter().rev() {
        if line.len() > room {
            break;
        }
        room -= line.len();
        kept += 1;
    }
    let dropped = claims.omitted + lines.len() - kept;
    for line in &lines[lines.len() - kept..] {
        out.push_str(line);
    }
    if dropped > 0 || claims.withheld > 0 {
        out.push_str(&format!(
            "{dropped} older claiming statements left out for size; {} withheld because they may hold a credential.\n",
            claims.withheld
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn a_claim_survives_later_narration() {
        let mut all = vec!["Ran the vacant-main control: result passed on 05:45 base".to_string()];
        all.extend((0..20).map(|i| format!("looking at file {i}")));
        let claims = select(&all);
        assert_eq!(claims.shown.len(), 1);
        let text = render(&claims);
        assert!(text.contains("vacant-main control") && text.contains("21 before"));
    }

    #[test]
    fn credential_looking_messages_are_counted_not_printed() {
        let claims = select(&said(&[
            "verified with token=abc123 in the header",
            "verified with sk-live-xyz",
            "verified blob AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA1111",
            "verified: tests passed",
        ]));
        assert_eq!(claims.withheld, 3);
        let text = render(&claims);
        assert!(text.contains("tests passed"));
        assert!(
            !text.contains("abc123") && !text.contains("sk-live") && !text.contains("AAAAAAAA")
        );
    }

    #[test]
    fn output_is_bounded_and_says_what_was_left_out() {
        let all: Vec<String> = (0..40)
            .map(|i| format!("measured result {i} {}", "x ".repeat(300)))
            .collect();
        let claims = select(&all);
        let text = render(&claims);
        assert!(text.len() <= BUDGET + 200, "{}", text.len());
        assert_eq!(claims.shown.len(), SHOWN);
        assert_eq!(claims.omitted, 35);
        assert!(text.contains("older claiming statements left out"));
        assert!(text.contains("result 39") && !text.contains("result 0 "));
    }

    #[test]
    fn plain_narration_is_never_shown_as_a_claim() {
        let claims = select(&said(&["reading the file", "next I will open it"]));
        assert!(claims.shown.is_empty());
        assert!(render(&claims).contains("may exist"));
    }
}
