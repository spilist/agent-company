use super::{
    Proposal, SHOW_LIMIT, clean,
    judge::{self, Judge},
};
use std::path::Path;

pub(super) fn adjudicate(
    root: &Path,
    proposals: Vec<Proposal>,
    now: i64,
) -> (Vec<(String, String)>, Option<String>) {
    if proposals.is_empty() {
        return (Vec::new(), None);
    }
    let judge = judge::Decisions::new();
    let identity = judge.identity();
    adjudicate_with(proposals, judge, root, now, identity)
}

pub(super) fn adjudicate_with(
    proposals: Vec<Proposal>,
    mut judge: impl Judge,
    root: &Path,
    now: i64,
    identity: String,
) -> (Vec<(String, String)>, Option<String>) {
    let mut cache = judge::Cache::load(root, now);
    let mut accepted = Vec::new();
    let mut failure: Option<String> = None;
    for proposal in proposals {
        let key = judge::Cache::key(&proposal.candidate, &identity);
        let verdict = match cache.lookup(&key, now) {
            Some(judge::Cached::Verdict(verdict)) => Some(verdict),
            Some(judge::Cached::Failed) => {
                failure = Some("이전 판정 요청이 실패해 잠시 다시 시도하지 않습니다.".into());
                None
            }
            None if cache.allow(48) => match judge.decide(&proposal.candidate) {
                Ok(verdict) => {
                    cache.record(key, Some(&verdict), now, 7 * 86_400, false);
                    Some(verdict)
                }
                Err(error) => {
                    failure = Some(error.to_string());
                    cache.record(key, None, now, 0, true);
                    None
                }
            },
            None => {
                failure = Some("The daily smell-classification budget is exhausted.".into());
                None
            }
        };
        let shown = verdict
            .as_ref()
            .filter(|verdict| judge::accepted(verdict))
            .and_then(|verdict| {
                judge::cited(verdict)
                    .into_iter()
                    .find_map(|index| proposal.candidate.facts.get(index))
            });
        if let Some(fact) = shown {
            accepted.push((
                proposal.subject,
                clean(&format!("{} · {}", proposal.summary, fact), 300),
            ));
            if accepted.len() == SHOW_LIMIT {
                break;
            }
        }
    }
    if let Err(error) = cache.save() {
        failure.get_or_insert_with(|| error.to_string());
    }
    (accepted, failure)
}
