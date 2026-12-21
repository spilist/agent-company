use super::{Result, board_text, client};
use serde_json::Value;
use std::path::Path;

pub(in crate::workspace) fn select_call(endpoint: &str, credential: &Path) -> Result<Value> {
    let view = client::bounded_state_call(
        endpoint,
        credential,
        "state?select=true",
        None,
        "Selection read",
        30,
    )?;
    let rows_typed = view["selection"].as_array().is_some_and(|rows| {
        rows.iter()
            .all(|row| row["task"].is_string() && row["candidate"].is_boolean())
    });
    let own_typed = view["comments"].is_array()
        && view["threads"].as_array().is_some_and(|threads| {
            threads.iter().all(|t| {
                t["id"].is_string() && t["generation"].is_u64() && t["target"]["kind"].is_string()
            })
        })
        && view["journal"]["tasks"].as_array().is_some_and(|tasks| {
            tasks
                .iter()
                .all(|t| t["id"].is_string() && t["state"]["phase"].is_string())
        });
    if !rows_typed || !own_typed || !view["actor"].is_string() {
        return Err("Workspace server did not answer the selection read; update the server".into());
    }
    Ok(view)
}

const DRILL: &str = "'.selection'";

fn text(row: &Value, key: &str) -> String {
    row[key].as_str().unwrap_or("").to_owned()
}

pub(super) fn selection_lines(view: &Value, availability: &str) -> Vec<String> {
    let rows = view["selection"].as_array().map_or(&[][..], Vec::as_slice);
    let mut lines = Vec::new();
    for row in rows.iter().filter(|row| row["candidate"] == true) {
        let goal = &row["goal"];
        let offer = view["idle_offer"]["goals"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|g| g["goal"] == goal["mission"]);
        let idle = offer.map_or("idle 기록 없음".to_owned(), |g| {
            format!(
                "idle {} since {}",
                g["idle_seconds"]
                    .as_u64()
                    .map_or("기록 없음".to_owned(), |n| format!("{n} seconds")),
                g["idle_since"].as_str().unwrap_or("기록 없음")
            )
        });
        lines.push(format!(
            "next {} {}{availability} {idle} · {} · {} · since {} · goal {} {} left {DRILL}",
            text(row, "task"),
            text(row, "title"),
            text(row, "ground"),
            text(row, "repository"),
            row["since"].as_str().unwrap_or("기록 없음"),
            goal["title"].as_str().unwrap_or("?"),
            goal["remaining"]
                .as_u64()
                .map_or("?".to_owned(), |n| n.to_string()),
        ));
    }
    if lines.is_empty() {
        lines.push(format!("next 없음 {DRILL}"));
    }
    for row in rows
        .iter()
        .filter(|row| row["candidate"] != true && row["phase"] == "ready")
    {
        let codes: Vec<String> = row["blocked"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|b| format!("{} {}", text(b, "code"), text(b, "detail")))
            .collect();
        lines.push(format!(
            "not now {} {} · {} {DRILL}",
            text(row, "task"),
            text(row, "title"),
            codes.join("; ")
        ));
    }
    lines
}

pub(super) fn look(endpoint: &str, credential: &str) -> Result<()> {
    let view = client::board_call(endpoint, Path::new(credential))?;
    let capacity = crate::slots::availability().ok();
    let mut lines = board_text::board_lines(&view, endpoint, credential);
    lines.push(match capacity {
        Some((free, limit)) => format!("empty slots {free} of {limit} (this CLI, ac slot list)"),
        None => "empty slots unknown (this CLI, check ac slot list)".to_owned(),
    });
    let availability = crate::slots::generated::vacancy_note(capacity.map(|(free, _)| free as u64));
    lines.extend(selection_lines(&view, &availability));
    let offer_drill = "'.idle_offer'";
    match view["idle_offer"]["held"].as_array() {
        Some(held) if !held.is_empty() => {
            for item in held {
                lines.push(format!(
                    "held {} {} by {} {offer_drill}",
                    item["task"].as_str().unwrap_or("?"),
                    item["title"].as_str().unwrap_or(""),
                    item["by"].as_str().unwrap_or("기록 없음"),
                ));
            }
        }
        _ => lines.push(format!("held 없음 {offer_drill}")),
    }
    println!("{}", lines.join("\n"));
    Ok(())
}
