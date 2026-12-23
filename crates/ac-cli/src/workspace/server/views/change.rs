use super::{Failure, Ready, Response, Value, Views, broken, json, respond};
use serde_json::Map;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex},
};

const KEPT: usize = 16;

#[derive(Default)]
pub(super) struct Sent(Mutex<VecDeque<(String, Arc<Ready>)>>);

impl Views {
    pub(in crate::workspace::server) async fn answer(
        &self,
        reader: &str,
        ready: Arc<Ready>,
        known: Option<&str>,
        headers: &axum::http::HeaderMap,
    ) -> Result<Response, Failure> {
        let base = headers.get("ac-base").and_then(|value| value.to_str().ok());
        let same = known.is_some_and(|known| known.contains(&ready.tag));
        let Some(base) = self.since(reader, base.unwrap_or_default(), (!same).then_some(&ready))
        else {
            return respond(ready, known, headers).await;
        };
        let whole = ready.clone();
        let changed = tokio::task::spawn_blocking(move || packed(&base, &whole));
        let changed = changed.await.map_err(broken)??;
        let smaller = changed.gzip.len() < ready.gzip.len();
        let chosen = if smaller { Arc::new(changed) } else { ready };
        respond(chosen, known, headers).await
    }

    fn since(&self, reader: &str, base: &str, next: Option<&Arc<Ready>>) -> Option<Arc<Ready>> {
        let mut sent = self.0.sent.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut take = |body: &str| {
            let at = sent
                .iter()
                .position(|(who, kept)| who == reader && kept.body == body)?;
            sent.remove(at)
        };
        let held = take(base);
        let next = next.map(|next| {
            take(&next.body);
            (reader.to_owned(), next.clone())
        });
        let changing = next.is_some();
        sent.extend(held.clone().into_iter().chain(next));
        while sent.len() > KEPT {
            sent.pop_front();
        }
        held.filter(|_| changing).map(|(_, kept)| kept)
    }
}

fn packed(base: &Ready, ready: &Ready) -> Result<Ready, Failure> {
    let read = |kept: &Ready| -> crate::workspace::Result<Value> {
        Ok(serde_json::from_slice(&kept.raw()?)?)
    };
    let (old, new) = (read(base).map_err(broken)?, read(ready).map_err(broken)?);
    let body = json!({"change": change(&old, &new).unwrap_or(json!({"o": {}}))});
    let changed = Ready::new(ready.tag.clone(), &body).map_err(broken)?;
    Ok(Ready {
        body: ready.body.clone(),
        ..changed
    })
}

fn change(old: &Value, new: &Value) -> Option<Value> {
    if old == new {
        return None;
    }
    Some(match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            let gone: Vec<_> = old.keys().filter(|key| !new.contains_key(*key)).collect();
            let fields: Map<String, Value> = new
                .iter()
                .filter_map(|(key, value)| {
                    let change = match old.get(key) {
                        Some(before) => change(before, value)?,
                        None => json!({"v": value}),
                    };
                    Some((key.clone(), change))
                })
                .collect();
            json!({"o": fields, "d": gone})
        }
        (Value::Array(old), Value::Array(new)) => json!({"a": rows(old, new)}),
        _ => json!({"v": new}),
    })
}

fn rows(old: &[Value], new: &[Value]) -> Vec<Value> {
    let same = |pair: &(&Value, &Value)| pair.0 == pair.1;
    let head = old.iter().zip(new).take_while(same).count();
    let (old_rest, new_rest) = (&old[head..], &new[head..]);
    let tail = (old_rest.iter().rev().zip(new_rest.iter().rev()))
        .take_while(same)
        .count();
    let text = |rows: &[Value]| -> Vec<String> { rows.iter().map(Value::to_string).collect() };
    let before = text(&old_rest[..old_rest.len() - tail]);
    let after = text(&new_rest[..new_rest.len() - tail]);
    let at: HashMap<&str, usize> = before
        .iter()
        .enumerate()
        .map(|(i, row)| (&**row, i))
        .collect();
    let kept: HashSet<&str> = after.iter().map(|row| &**row).collect();
    let mut runs: Vec<Result<(usize, usize), Value>> = vec![Ok((0, head))];
    let mut next = 0;
    for (row, text) in new_rest.iter().zip(&after) {
        if let Some(&i) = at.get(&**text) {
            match runs.last_mut() {
                Some(Ok((start, length))) if *start + *length == head + i => *length += 1,
                _ => runs.push(Ok((head + i, 1))),
            }
            next = i + 1;
        } else if before.get(next).is_some_and(|text| !kept.contains(&**text)) {
            let mut row = change(&old_rest[next], row).unwrap_or_else(|| json!({"v": row}));
            row["i"] = json!(head + next);
            runs.push(Err(row));
            next += 1;
        } else {
            runs.push(Err(json!({"v": row})));
        }
    }
    runs.push(Ok((old.len() - tail, tail)));
    runs.into_iter()
        .filter(|run| !matches!(run, Ok((_, 0))))
        .map(|run| run.map_or_else(|row| row, |(start, length)| json!([start, length])))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Value, change, json};

    fn apply(old: &Value, change: &Value) -> Value {
        if let Some(value) = change.get("v") {
            return value.clone();
        }
        if let Some(fields) = change["o"].as_object() {
            let mut out = old.as_object().unwrap().clone();
            for gone in change["d"].as_array().into_iter().flatten() {
                out.remove(gone.as_str().unwrap());
            }
            for (key, change) in fields {
                let value = apply(out.get(key).unwrap_or(&Value::Null), change);
                out.insert(key.clone(), value);
            }
            return Value::Object(out);
        }
        let rows = |row: &Value| match row.as_array() {
            Some(run) => {
                let (start, length) = (run[0].as_u64().unwrap(), run[1].as_u64().unwrap());
                old.as_array().unwrap()[start as usize..(start + length) as usize].to_vec()
            }
            None => vec![apply(
                row["i"].as_u64().map_or(&Value::Null, |i| &old[i as usize]),
                row,
            )],
        };
        change["a"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(rows)
            .collect()
    }

    #[test]
    fn a_change_rebuilds_the_answer_it_was_made_from() {
        let row =
            |id: usize, text: &str| json!({"id": id, "text": text, "deep": {"rows": [id, id]}});
        let lists: Vec<Value> = vec![
            json!([]),
            json!([row(1, "a"), row(2, "b"), row(3, "c"), row(4, "d")]),
            json!([row(2, "b"), row(3, "c"), row(4, "d"), row(5, "e")]),
            json!([
                row(1, "a"),
                row(2, "changed"),
                row(3, "c"),
                row(9, "new"),
                row(4, "d")
            ]),
            json!([
                row(4, "d"),
                row(3, "c"),
                row(2, "b"),
                row(1, "a"),
                row(1, "a")
            ]),
            json!([[1, 2], [3], [1, 2], []]),
            json!([[3], [1, 2], null, "text"]),
        ];
        for old in &lists {
            for new in &lists {
                let (old, new) = (
                    json!({"rows": old, "gone": 1, "kept": {"v": [1]}}),
                    json!({"rows": new, "kept": {"v": [1]}, "come": null}),
                );
                let change = change(&old, &new).unwrap();
                assert_eq!(apply(&old, &change), new, "{old} {change}");
            }
        }
    }

    #[test]
    fn one_changed_row_is_sent_without_the_others() {
        let rows = |changed: usize| -> Value {
            (0..500)
                .map(|id| json!({"id": id, "text": "t".repeat(200), "read": id == changed}))
                .collect()
        };
        let sent = change(
            &json!({"rows": rows(9), "rest": "r".repeat(9000)}),
            &json!({"rows": rows(400), "rest": "r".repeat(9000)}),
        );
        assert!(sent.unwrap().to_string().len() < 300);
    }
}
