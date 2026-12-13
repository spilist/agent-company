use super::*;

pub(super) struct Receipt {
    pub(super) evidence: Value,
    legacy: Value,
    clear: bool,
}

impl Receipt {
    pub(super) fn matches(&self, recorded: &Value) -> bool {
        self.evidence == *recorded
            || self.legacy == *recorded
            || (self.clear
                && review_key(&self.evidence).is_some_and(|key| review_key(recorded) == Some(key)))
    }
}

pub(super) fn receipt(gh: &GitHub, number: u64, head: &str, pr: &Value) -> Result<Receipt> {
    let items = gh.issue_comments(number)?;
    let author = field(&pr["user"], "login")?;
    let comments = external::comments_from_api(&items);
    let base = field(&pr["base"], "sha")?;
    let review = external::review_for(head, Some(base), &comments, author)
        .ok_or("No complete Independent review · Ready for this head and base yet")?;
    let comment = &items[review.index];
    if comment["user"]["login"] != "spilist" {
        return Err("Unrecognized independent review account".into());
    }
    let id = comment["id"].as_u64().ok_or("Missing review identity")?;
    if !review.passed() {
        return Err(Blocker(format!(
            "Reviewed head: {head}, Blocker {}, {} answered. See PR #{number} comment {id}. {}",
            review.blockers,
            review.answers.len(),
            review.samples.join("\n")
        ))
        .into());
    }
    let digest = crate::storage::digest(comments[review.index].body.as_bytes());
    let answers = serde_json::to_string(&review.answers)?;
    let observation = format!(
        "Reviewed head: {head}, Blocker {}, answers {answers}",
        review.blockers
    );
    let evidence = |scope: &str| {
        json!({
            "reference": format!("https://github.com/{REPO}/pull/{number}#issuecomment-{id}"),
            "observation": format!("{observation}{scope}, review SHA256 {digest}")
        })
    };
    Ok(Receipt {
        evidence: evidence(&format!(", Base: {base}")),
        legacy: evidence(""),
        clear: review.blockers == 0,
    })
}

fn review_key(receipt: &Value) -> Option<(&str, &str)> {
    let reference = receipt["reference"].as_str()?;
    let (observation, digest) = receipt["observation"]
        .as_str()?
        .rsplit_once(", review SHA256 ")?;
    (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some((reference, observation))
}

// Only the original reporter can supply a supplementary receipt at submission.
// The new receipt must match both remote reads byte for byte.
pub(super) fn renewed(row: &Value, current: &Receipt, head: &str, base: &str) -> bool {
    let Some((reference, observation)) = review_key(row) else {
        return false;
    };
    let prefix = format!("Reviewed head: {head}, Blocker 0, answers {{}}, Base: ");
    current.clear
        && current.evidence["reference"] == reference
        && observation
            .strip_prefix(&prefix)
            .is_some_and(|old| oid(old) && old != base)
}
