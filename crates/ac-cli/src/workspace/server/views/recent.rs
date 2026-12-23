use super::{Failure, Ready, Value, broken};
use std::{collections::HashSet, sync::Arc};

pub(in crate::workspace::server) const SCOPE: &str = "recent";

pub(in crate::workspace::server) async fn cut(ready: Arc<Ready>) -> Result<Arc<Ready>, Failure> {
    let cut = move || {
        let raw = ready.raw().map_err(broken)?;
        let whole = serde_json::from_slice(&raw).map_err(broken)?;
        let cut = Ready::new(ready.tag.clone(), &recent(whole)).map_err(broken)?;
        Ok(Arc::new(cut))
    };
    tokio::task::spawn_blocking(cut).await.map_err(broken)?
}

fn recent(mut whole: Value) -> Value {
    let actor = whole["actor"].take();
    let named = |rows: &Value, key: &str, keep: &dyn Fn(&Value) -> bool| -> HashSet<String> {
        let rows = rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| keep(row));
        rows.filter_map(|row| row[key].as_str().map(str::to_owned))
            .collect()
    };
    let retain = |rows: &mut Value, keep: &dyn Fn(&Value) -> bool| {
        if let Some(rows) = rows.as_array_mut() {
            rows.retain(keep);
        }
    };
    let within = |ids: &HashSet<String>, id: &Value| id.as_str().is_some_and(|id| ids.contains(id));
    let mine = |row: &Value| row["actor"] == actor || !row["relay"].is_null();
    let shown = named(&whole["comments"], "thread", &mine);
    let own = named(&whole["comments"], "id", &mine);
    retain(&mut whole["comments"], &|row| {
        within(&shown, &row["thread"])
    });
    retain(&mut whole["threads"], &|row| within(&shown, &row["id"]));
    retain(&mut whole["frames"], &|row| within(&shown, &row["thread"]));
    retain(&mut whole["questions"], &|row| {
        let reviewed = row["recognition"]["reviewed"].as_array();
        within(&own, &row["answer"])
            || within(&own, &row["id"])
            || reviewed.is_some_and(|ids| ids.iter().any(|id| within(&own, id)))
    });
    retain(&mut whole["message_outcomes"], &|row| {
        within(&own, &row["source"])
    });
    retain(&mut whole["owed_replies"], &|row| {
        within(&own, &row["comment"])
    });
    let targets: HashSet<String> = (whole["threads"].as_array().into_iter().flatten())
        .filter_map(|row| row["target"]["id"].as_str().map(str::to_owned))
        .collect();
    retain(&mut whole["journal"]["tasks"], &|row| {
        within(&targets, &row["id"])
    });
    retain(&mut whole["goals"], &|row| {
        within(&targets, &row["mission"])
    });
    let mut speakers = named(&whole["comments"], "actor", &|_| true);
    speakers.extend(named(&whole["owed_replies"], "session", &|_| true));
    speakers.extend(targets);
    retain(&mut whole["sessions"], &|row| within(&speakers, &row["id"]));
    if let Some(journal) = whole["journal"].as_object_mut() {
        journal.retain(|key, _| key == "tasks");
    }
    whole["actor"] = actor;
    if let Some(fields) = whole.as_object_mut() {
        fields.retain(|key, _| {
            matches!(
                key.as_str(),
                "actor"
                    | "boards"
                    | "comments"
                    | "frames"
                    | "goals"
                    | "journal"
                    | "message_outcomes"
                    | "owed_replies"
                    | "own_messages"
                    | "questions"
                    | "screen"
                    | "screen_pending"
                    | "sessions"
                    | "terminal"
                    | "threads"
            )
        });
    }
    whole
}
