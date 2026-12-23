use super::{Result, snapshot, task_view};
use crate::workspace::threads;
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path};

const BEFORE: usize = 200;
const LENGTH: usize = 600;

#[derive(Clone, Copy, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::workspace) enum Links {
    #[default]
    None,
    Pages,
    All,
}

fn around(body: &str, wanted: &[String]) -> Option<String> {
    let lower = body.to_lowercase();
    let at = wanted
        .iter()
        .filter_map(|text| lower.find(&text.to_lowercase()))
        .min()?;
    let start = lower[..at].chars().count().saturating_sub(BEFORE);
    Some(body.chars().skip(start).take(LENGTH).collect())
}

fn mentions(body: &str, wanted: &[String]) -> Option<String> {
    let hits = wanted.iter().flat_map(|text| body.match_indices(text));
    let mut hits: Vec<_> = hits
        .map(|(at, text)| {
            let start = body.floor_char_boundary(at.saturating_sub(BEFORE));
            (start, body.ceil_char_boundary(at + text.len() + BEFORE))
        })
        .collect();
    hits.sort_unstable();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (start, end) in hits {
        match runs.last_mut() {
            Some(run) if start <= run.1 => run.1 = run.1.max(end),
            _ => runs.push((start, end)),
        }
    }
    let texts: Vec<_> = runs.iter().map(|run| &body[run.0..run.1]).collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}

pub(in crate::workspace) fn find(
    root: &Path,
    viewer: &str,
    text: &str,
    links: Links,
) -> Result<Value> {
    let wanted: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    snapshot::read(root, |tx| {
        let viewer = Some(viewer);
        let said = task_view::comment_facts(tx, &threads::outline(tx)?, viewer)?;
        let mut statement = tx.prepare(
            "SELECT c.thread,c.id,c.actor,c.body,(SELECT a.body FROM workspace_amendments a
                 WHERE a.comment=c.id ORDER BY a.sequence DESC LIMIT 1),
                 (SELECT json_extract(q.document,'$.grounds') FROM workspace_questions q WHERE q.id=c.id)
             FROM workspace_comments c ORDER BY c.sequence",
        )?;
        let mut rows = statement.query([])?;
        let every = links == Links::All;
        let (mut found, mut matches) = (HashSet::new(), Vec::new());
        while links != Links::Pages
            && let Some(row) = rows.next()?
        {
            let (thread, id) = (row.get_ref(0)?.as_str()?, row.get_ref(1)?.as_str()?);
            let Some(facts) = said.facts.get(thread).filter(|_| !found.contains(thread)) else {
                continue;
            };
            let actor = row.get_ref(2)?.as_str()?;
            if said.landing.contains(id)
                || task_view::is_dropped(viewer, facts.opened_by_commander, actor, id)
            {
                continue;
            }
            let original = row.get_ref(3)?.as_str()?;
            let amended = row.get_ref(4)?.as_str_or_null()?;
            let text = if every {
                let grounds = row.get_ref(5)?.as_str_or_null()?.unwrap_or_default();
                mentions(
                    &format!("{}\n{grounds}", amended.unwrap_or(original)),
                    &wanted,
                )
            } else {
                let bodies = [amended, Some(original)];
                bodies
                    .into_iter()
                    .flatten()
                    .find_map(|body| around(body, &wanted))
            };
            if let Some(text) = text {
                if !every {
                    found.insert(thread.to_owned());
                }
                matches.push(json!({"thread": thread, "id": id, "text": text}));
            }
        }
        if links != Links::None {
            let mut statement = tx.prepare(
                "SELECT p.thread,p.id,json_extract(d.document,'$.content')
                 FROM workspace_publications p JOIN workspace_proposals d ON d.id=p.proposal
                 WHERE p.state='published' ORDER BY p.sequence",
            )?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let (thread, id) = (row.get_ref(0)?.as_str()?, row.get_ref(1)?.as_str()?);
                if said.facts.contains_key(thread)
                    && let Some(text) = mentions(row.get_ref(2)?.as_str()?, &wanted)
                {
                    matches.push(json!({"thread": thread, "page": id, "text": text}));
                }
            }
        }
        Ok(json!({"matches": matches}))
    })
}

#[cfg(test)]
mod tests {
    use super::mentions;

    #[test]
    fn every_mention_of_a_message_is_kept_with_the_words_around_it() {
        let far = "가".repeat(900);
        let body = format!("Guide {far} guide {far} ?wiki=page-1");
        let wanted = ["Guide".to_owned(), "page-1".to_owned()];
        let found = mentions(&body, &wanted).unwrap();
        assert!(found.starts_with("Guide ") && found.ends_with("?wiki=page-1"));
        assert!(!found.contains(" guide ") && found.len() < 2_000);
        assert_eq!(mentions("a guide", &wanted), None);
    }
}
