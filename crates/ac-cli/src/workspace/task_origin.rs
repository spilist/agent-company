//! Where a task's words came from, derived from `show` for the worker.
//!
//! The summary separates the commander's words at creation from a verified scope that holds none,
//! from a source nobody linked, from the mission's authority source, from the requirements'
//! author and from what arrived after creation. It names records by ID and count only; bodies stay
//! where `show` already carries them. Nothing here guesses relevance or authorship.

use super::generated::origin_words;
use serde_json::{Value, json};

fn find<'a>(list: &'a Value, pred: impl Fn(&Value) -> bool) -> Option<&'a Value> {
    list.as_array()?.iter().find(|v| pred(v))
}

fn thread_comments<'a>(view: &'a Value, thread: &str) -> Vec<&'a Value> {
    let mut list: Vec<&Value> = view["comments"]
        .as_array()
        .map(|c| c.iter().filter(|c| c["thread"] == thread).collect())
        .unwrap_or_default();
    list.sort_by_key(|c| c["sequence"].as_i64());
    list
}

fn commander_ids<'a>(list: impl IntoIterator<Item = &'a &'a Value>) -> Vec<Value> {
    list.into_iter()
        .filter(|c| c["actor"] == "commander")
        .map(|c| c["id"].clone())
        .collect()
}

/// An amendment strictly after `at` was not part of the creation scope; `work_sources` takes
/// amendments recorded at or before it. Unreadable times count as later so nothing is hidden.
fn amended_after(comment: &Value, at: &str) -> bool {
    let Some(amended) = comment["amended"]["at"].as_str() else {
        return false;
    };
    match (
        super::task_time::timestamp(amended),
        super::task_time::timestamp(at),
    ) {
        (Some(a), Some(b)) => a > b,
        _ => true,
    }
}

/// Derive the origin summary for `task` from a `show` snapshot.
pub(crate) fn derive(view: &Value, task: &str) -> Value {
    let Some(journal_task) = find(&view["journal"]["tasks"], |t| t["id"] == task) else {
        return json!({
            "kind": "unknown",
            "words": origin_words(false, false, 0),
            "missing": ["The task is not in this view, so nothing about its words can be established."],
        });
    };
    let revisions = journal_task["revisions"].as_array();
    let first_actor = revisions
        .and_then(|r| r.first())
        .and_then(|r| r["actor"].as_str())
        .unwrap_or("");
    let requirements_by = revisions
        .and_then(|r| r.last())
        .and_then(|r| r["actor"].as_str())
        .unwrap_or("");
    let task_thread = find(&view["threads"], |t| {
        t["target"]["kind"] == "task" && t["target"]["id"] == task
    })
    .and_then(|t| t["id"].as_str());
    let work = view["interpretations"].as_array().and_then(|i| {
        i.iter()
            .filter(|i| i["kind"] == "work" && i["object"] == task)
            .last()
    });
    let mission_source = journal_task["mission"].as_str().and_then(|m| {
        find(&view["journal"]["missions"], |x| x["id"] == m)
            .and_then(|x| x["revisions"].as_array()?.last())
            .map(|r| json!({"session": r["source"]["session"], "event": r["source"]["event"]}))
    });
    let mut missing: Vec<String> = Vec::new();
    if requirements_by != "commander" {
        missing.push(format!("The requirements were written by {requirements_by}; any quotation in them is that author's transcription, not a verified original."));
    }
    if mission_source.is_some() {
        missing.push(
            "The mission source names the authority the mission cites, not this task's request."
                .into(),
        );
    }
    let task_comments = task_thread
        .map(|t| thread_comments(view, t))
        .unwrap_or_default();
    let (kind, words, scope, opening) = if let Some(work) = work {
        let thread = work["thread"].as_str().unwrap_or("");
        let covered = work["basis"]["coverage"]["count"].as_u64();
        let entry = find(&view["work_sources"], |e| e["task"] == task);
        let verified = entry.is_some_and(|e| e["state"] == "verified");
        let commander = entry
            .filter(|_| verified)
            .and_then(|e| e["messages"].as_array())
            .map(|m| m.len() as u64);
        let words = origin_words(true, verified && covered.is_some(), commander.unwrap_or(0));
        match (verified, commander) {
            (true, Some(0)) => missing.push(format!("The creation scope of conversation {thread} was verified with {} messages and none is the commander's: the commander's words for this work are not in that scope.", covered.unwrap_or(0))),
            (true, _) => {}
            _ => missing.push(format!("The creation scope of conversation {thread} could not be verified ({}); the commander's words at creation are unknown, not zero.", entry.and_then(|e| e["reason"].as_str()).unwrap_or("no source projection for this work"))),
        }
        let scope = json!({
            "thread": thread,
            "state": if verified { "verified" } else { "unknown" },
            "covered_messages": covered,
            "commander_messages": commander,
            "other_messages": covered.zip(commander).map(|(c, n)| c.saturating_sub(n)),
            "other_meaning": "Messages by main, peers or the controller in the scope: citations and requests, not commander originals.",
        });
        ("work", words, scope, None)
    } else {
        let opening = task_comments.first().copied();
        let by = opening.and_then(|c| c["actor"].as_str()).unwrap_or("");
        let commander_open = first_actor == "commander";
        let verified = commander_open && by == "commander";
        let words = origin_words(commander_open, verified, u64::from(verified));
        if commander_open && !verified {
            missing.push("The commander opened this task but its opening message is not visible here; the commander's words at creation are unknown.".into());
        }
        if !commander_open {
            missing.push(format!("{first_actor} opened this task without a linked conversation; the commander's words at creation are unknown, not zero."));
        }
        let scope = json!({
            "thread": task_thread,
            "opening": opening.map(|c| c["id"].clone()),
            "opened_by": by,
        });
        let kind = if commander_open {
            "commander_open"
        } else {
            "delegated_open"
        };
        (kind, words, scope, opening)
    };
    let mut later = serde_json::Map::new();
    if let Some(thread) = task_thread {
        let after: Vec<&Value> = task_comments
            .iter()
            .copied()
            .filter(|c| opening.is_none_or(|o| c["id"] != o["id"]))
            .collect();
        let mut amended = Vec::new();
        if let Some(o) = opening
            && o["actor"] == "commander"
            && let Some(at) = revisions
                .and_then(|r| r.first())
                .and_then(|r| r["recorded_at"].as_str())
            && amended_after(o, at)
        {
            amended.push(o["id"].clone());
        }
        later.insert(
            "task_thread".into(),
            json!({"thread": thread, "commander": commander_ids(&after), "amended_after_creation": amended}),
        );
    }
    if let Some(work) = work {
        let thread = work["thread"].as_str().unwrap_or("");
        let at = work["recorded_at"].as_str().unwrap_or("");
        let comments = thread_comments(view, thread);
        let last = work["basis"]["coverage"]["last_message"].as_str();
        let boundary = last.and_then(|l| comments.iter().position(|c| c["id"] == l));
        let value = match boundary {
            Some(i) => {
                let (inside, after) = comments.split_at(i + 1);
                let amended: Vec<&Value> = inside
                    .iter()
                    .copied()
                    .filter(|c| amended_after(c, at))
                    .collect();
                json!({
                    "thread": thread,
                    "commander_after_scope": commander_ids(after),
                    "amended_after_creation": commander_ids(&amended),
                    "relevance": "unknown",
                    "meaning": "This conversation may feed other work, so a later message here is not established as a correction of this task.",
                })
            }
            None => {
                missing.push(format!("The last message of the creation scope is not visible in conversation {thread}, so what arrived there after creation is unknown."));
                json!({"thread": thread, "state": "unknown"})
            }
        };
        later.insert("source_conversation".into(), value);
    }
    if let Some(reference) = journal_task["reference"]
        .as_str()
        .and_then(|r| r.strip_prefix("ac:thread:"))
        && Some(reference) != work.and_then(|w| w["thread"].as_str())
    {
        let comments = thread_comments(view, reference);
        missing.push(format!("Conversation {reference} is referenced; its commander messages are what it holds now, not a scope fixed at creation."));
        later.insert(
            "reference_thread".into(),
            json!({"thread": reference, "commander": commander_ids(&comments), "scope": "current"}),
        );
    }
    json!({
        "kind": kind,
        "words": words,
        "scope": scope,
        "mission_source": mission_source,
        "requirements_by": requirements_by,
        "later": later,
        "missing": missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amendment_at_the_creation_instant_belongs_to_the_scope_not_later() {
        let c = |at: &str| json!({"amended": {"at": at}});
        let created = "2026-01-01T00:00:01.000Z";
        assert!(!amended_after(&c(created), created));
        assert!(amended_after(&c("2026-01-01T00:00:01.001Z"), created));
        assert!(amended_after(&c("not a time"), created));
        assert!(!amended_after(&json!({}), created));
    }

    #[test]
    fn a_referenced_conversation_is_current_input_and_never_the_creation_scope() {
        let view = json!({
            "journal": {"tasks": [{"id": "t", "reference": "ac:thread:origin", "mission": "m",
                "revisions": [{"actor": "main", "recorded_at": "2026-01-01T00:00:00Z"}]}],
                "missions": [{"id": "m", "revisions": [{"source": {"session": "s", "event": "e"}}]}]},
            "threads": [{"id": "t", "target": {"kind": "task", "id": "t"}}],
            "comments": [
                {"id": "open", "thread": "t", "actor": "main", "sequence": 1},
                {"id": "said", "thread": "origin", "actor": "commander", "sequence": 0},
            ],
        });
        let o = derive(&view, "t");
        assert_eq!(o["kind"], "delegated_open");
        assert_eq!(o["words"], "unknown");
        assert_eq!(o["later"]["reference_thread"]["commander"], json!(["said"]));
        assert_eq!(o["later"]["reference_thread"]["scope"], "current");
        assert_eq!(o["mission_source"], json!({"session": "s", "event": "e"}));
    }

    #[test]
    fn an_invisible_scope_boundary_leaves_later_input_unknown_not_empty() {
        let view = json!({
            "journal": {"tasks": [{"id": "t", "revisions": [{"actor": "main"}]}]},
            "interpretations": [{"kind": "work", "object": "t", "thread": "c",
                "recorded_at": "2026-01-01T00:00:00Z",
                "basis": {"coverage": {"count": 2, "last_message": "hidden"}}}],
            "work_sources": [{"task": "t", "state": "verified", "messages": [{}]}],
            "comments": [{"id": "seen", "thread": "c", "actor": "commander", "sequence": 1}],
        });
        let o = derive(&view, "t");
        assert_eq!(o["words"], "verified");
        assert_eq!(o["later"]["source_conversation"]["state"], "unknown");
        assert!(
            o["later"]["source_conversation"]
                .get("commander_after_scope")
                .is_none()
        );
    }
}
