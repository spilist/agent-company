//! The phone's small state views, kept per revision so that opening the board never waits for the
//! workspace's whole history to be read again.
//!
//! An answer built for the journal's current revision is served as it is. After the journal
//! changes, the previous answer is still served at once and one background build replaces it, so
//! the answer may trail the journal by one build and by no more than `MAX_STALE`; the next read
//! then carries the new tag. Nothing is dropped: the answer is the view the request path builds.
use super::state::{Selection, build};
use super::{Actor, App, Arc, Json, StatusCode, Value, json};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

/// The oldest answer served while a replacement is built; an older one is built on the request.
const MAX_STALE: Duration = Duration::from_secs(600);
/// An answer for an unchanged revision is rebuilt after this, for the clock-driven parts of the tag.
const FRESH: Duration = Duration::from_secs(5);

struct Entry {
    revision: Option<i64>,
    at: Instant,
    answer: Arc<Value>,
    building: bool,
}

#[derive(Default)]
pub(super) struct Views(Mutex<HashMap<String, Entry>>);

fn answer(held: &Value, known: Option<&axum::http::HeaderValue>) -> Value {
    let tag = held["tag"].as_str().unwrap_or_default();
    if known.is_some_and(|k| k.to_str().is_ok_and(|k| k.contains(tag))) {
        json!({"tag": tag})
    } else {
        held.clone()
    }
}

pub(super) async fn read(
    app: &Arc<App>,
    actor: &Actor,
    selection: &Selection,
    kind: &'static str,
    known: Option<axum::http::HeaderValue>,
) -> std::result::Result<Value, (StatusCode, Json<Value>)> {
    let key = format!("{:?}{}{kind}", app.started, actor.0);
    let revision = app.revision();
    let served = {
        let mut views = app.views.0.lock().unwrap_or_else(|e| e.into_inner());
        views.get_mut(&key).and_then(|entry| {
            let age = entry.at.elapsed();
            let current = revision.is_some() && entry.revision == revision && age < FRESH;
            if current {
                return Some(entry.answer.clone());
            }
            if age >= MAX_STALE {
                return None;
            }
            if !entry.building {
                entry.building = true;
                let (app, actor, selection, key) =
                    (app.clone(), actor.clone(), selection.clone(), key.clone());
                tokio::task::spawn_blocking(move || {
                    let built = build(&app, &actor, &selection, kind, None);
                    let mut views = app.views.0.lock().unwrap_or_else(|e| e.into_inner());
                    match (built, views.get_mut(&key)) {
                        (Ok(built), Some(entry)) => {
                            *entry = Entry {
                                revision,
                                at: Instant::now(),
                                answer: Arc::new(built),
                                building: false,
                            }
                        }
                        (_, Some(entry)) => entry.building = false,
                        _ => {}
                    }
                });
            }
            Some(entry.answer.clone())
        })
    };
    if let Some(held) = served {
        return Ok(answer(&held, known.as_ref()));
    }
    // No usable answer: build one here and keep it.
    let (app, actor, selection) = (app.clone(), actor.clone(), selection.clone());
    let (cached, owner) = (app.clone(), actor.clone());
    let built = super::blocking(move || build(&app, &actor, &selection, kind, None))
        .await?
        .0;
    let held = Arc::new(built);
    cached
        .views
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            format!("{:?}{}{kind}", cached.started, owner.0),
            Entry {
                revision,
                at: Instant::now(),
                answer: held.clone(),
                building: false,
            },
        );
    Ok(answer(&held, known.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_answer_is_replaced_by_its_tag_only_for_the_reader_who_has_it() {
        let held = json!({"tag": "\"a\"", "view": {"rows": 1}});
        let known = axum::http::HeaderValue::from_static("\"a\"");
        assert_eq!(answer(&held, Some(&known)), json!({"tag": "\"a\""}));
        let other = axum::http::HeaderValue::from_static("\"b\"");
        assert_eq!(answer(&held, Some(&other)), held);
        assert_eq!(answer(&held, None), held);
    }
}
