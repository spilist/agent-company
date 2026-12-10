//! The conversations in the order the commander last wrote in them, and a search of what was said.

use crate::workspace::{Result, types::Comment};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The first line of a message, cut to a length a list can show.
fn line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .chars()
        .take(120)
        .collect()
}

#[derive(Debug, Serialize)]
pub struct LastWord {
    pub who: String,
    pub at: String,
    pub line: String,
}

#[derive(Debug, Serialize)]
pub struct Recent {
    pub thread: String,
    /// When the commander last wrote here; none where the commander never has.
    pub commander_at: Option<String>,
    pub last: LastWord,
}

/// Each conversation with words in it, the commander's most recent first, then those the commander never wrote in by their last word.
pub fn recent(comments: &[Comment]) -> Vec<Recent> {
    let mut found = HashMap::<&str, Recent>::new();
    for c in comments {
        let entry = found.entry(&c.thread).or_insert_with(|| Recent {
            thread: c.thread.clone(),
            commander_at: None,
            last: LastWord {
                who: String::new(),
                at: String::new(),
                line: String::new(),
            },
        });
        if c.actor == "commander" && entry.commander_at.as_deref() < Some(&c.recorded_at) {
            entry.commander_at = Some(c.recorded_at.clone());
        }
        if entry.last.at < c.recorded_at {
            entry.last = LastWord {
                who: c.actor.clone(),
                at: c.recorded_at.clone(),
                line: line(&c.body),
            };
        }
    }
    let mut list: Vec<Recent> = found.into_values().collect();
    list.sort_by(|a, b| {
        let key = |r: &Recent| (r.commander_at.clone(), r.last.at.clone());
        key(b).cmp(&key(a)).then_with(|| a.thread.cmp(&b.thread))
    });
    list
}

/// The most conversations a search returns.
const HITS: usize = 50;

/// The conversations whose messages, at their latest text, contain `query`, newest match first.
pub fn search(db: &Connection, query: &str) -> Result<Value> {
    let wanted = query.trim().to_lowercase();
    if wanted.is_empty() {
        return Err("A search needs some text".into());
    }
    let mut statement = db.prepare(
        "SELECT c.thread,c.id,c.actor,c.recorded_at,COALESCE((SELECT a.body FROM workspace_amendments a WHERE a.comment=c.id ORDER BY a.sequence DESC LIMIT 1),c.body) FROM workspace_comments c ORDER BY c.sequence DESC",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut hits: Vec<(String, Value, u64)> = vec![];
    for row in rows {
        let (thread, comment, who, at, text) = row?;
        if !text.to_lowercase().contains(&wanted) {
            continue;
        }
        if let Some(seen) = hits.iter_mut().find(|h| h.0 == thread) {
            seen.2 += 1;
        } else if hits.len() < HITS {
            let found = json!({"comment":comment,"who":who,"at":at,"line":line(&text)});
            hits.push((thread, found, 1));
        }
    }
    Ok(json!({"query":query,"threads":hits.into_iter().map(|(thread,mut found,count)| {
        found["thread"] = json!(thread);
        found["count"] = json!(count);
        found
    }).collect::<Vec<_>>()}))
}
