use super::{Result, board_text, client};
use serde_json::{Value, json};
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
    if valid_selection(&view).is_none() {
        return Err(
            "Workspace server returned invalid selection or ownership data; update the server"
                .into(),
        );
    }
    Ok(view)
}

pub(in crate::workspace) fn cron_call(endpoint: &str, credential: &Path) -> Result<Value> {
    let mut view = client::wake_call(endpoint, credential)?;
    let mut own = view["own"].take();
    let chosen = json!({
        "actor": view["actor"].take(),
        "uncovered": view["uncovered"].take(),
        "rest": view["rest"].take(),
        "selection": view["selection"].take(),
        "journal": {"tasks": own["tasks"].take()},
        "threads": own["threads"].take(),
    });
    if valid_selection(&chosen).is_none() {
        return Err(
            "Workspace server's wake read lacks valid selection rows; update the server".into(),
        );
    }
    Ok(chosen)
}

fn name(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.trim().is_empty())
}

fn valid_selection(view: &Value) -> Option<()> {
    use std::collections::{HashMap, HashSet};

    let actor = name(&view["actor"])?;
    let mut threads = HashMap::new();
    let mut targets = HashSet::new();
    for thread in view["threads"].as_array()? {
        let id = name(&thread["id"])?;
        let task = name(&thread["target"]["id"])?;
        thread["generation"].as_u64()?;
        if thread["session"] != actor
            || thread["target"]["kind"] != "task"
            || threads.insert(id, task).is_some()
        {
            return None;
        }
        targets.insert(task);
    }
    let mut rows = HashMap::new();
    for row in view["selection"].as_array()? {
        let task = name(&row["task"])?;
        let phase = row["phase"].as_str()?;
        let candidate = row["candidate"].as_bool()?;
        let blocked = row["blocked"].as_array()?;
        for reason in blocked {
            name(&reason["code"])?;
        }
        let route = row["route"].as_str();
        if !matches!(phase, "ready" | "running" | "waiting" | "reported")
            || rows.insert(task, phase).is_some()
            || candidate != blocked.is_empty()
            || (route == Some("mine")) != (threads.get(task) == Some(&task))
        {
            return None;
        }
        if candidate {
            name(&row["repository"])?;
            name(&row["goal"]["mission"])?;
            row["goal"]["remaining"].as_u64()?;
            let rank = usize::try_from(row["rank"].as_u64()?).ok()?;
            let routes = match (phase, rank) {
                ("ready", _) => &["main", "open", "mine"][..],
                ("waiting", 0 | 1) => &["main", "open", "mine", "assigned", "unregistered"],
                _ => return None,
            };
            if !routes.contains(&route?)
                || super::perf::automatic(task)
                || *super::worker::selection::GROUNDS.get(rank)? != row["ground"].as_str()?
            {
                return None;
            }
        }
    }
    let mut sorties = HashSet::new();
    for task in view["journal"]["tasks"].as_array()? {
        let id = name(&task["id"])?;
        let phase = task["state"]["phase"].as_str()?;
        let finished = matches!(phase, "accepted" | "cancelled");
        if !targets.remove(id) || rows.get(id).copied() != (!finished).then_some(phase) {
            return None;
        }
        if phase == "waiting" {
            for id in task["unread"].as_array()? {
                name(id)?;
            }
        }
        let history = task["sorties"].as_array()?;
        for sortie in history {
            name(&sortie["owner"])?;
            if !sorties.insert(name(&sortie["id"])?) {
                return None;
            }
        }
        let current = task.get("current_sortie")?;
        if current.is_null() {
            if matches!(phase, "running" | "waiting") {
                return None;
            }
        } else if phase == "ready" || current != &history.last()?["id"] {
            return None;
        }
    }
    targets.is_empty().then_some(())
}

pub(in crate::workspace) fn unstarted(row: &Value) -> bool {
    let mut codes = row["blocked"].as_array().into_iter().flatten();
    row["phase"] == "ready" || (row["phase"] == "waiting" && codes.all(|b| b["code"] != "phase"))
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
            "candidate {} {}{availability} {idle} · {} · {} · since {} · goal {} {} left{} {DRILL}",
            text(row, "task"),
            text(row, "title"),
            text(row, "ground"),
            text(row, "repository"),
            row["since"].as_str().unwrap_or("기록 없음"),
            goal["title"].as_str().unwrap_or("?"),
            goal["remaining"]
                .as_u64()
                .map_or("?".to_owned(), |n| n.to_string()),
            row["last"]
                .as_str()
                .map_or(String::new(), |why| format!(" · offered last: {why}")),
        ));
    }
    if lines.is_empty() {
        lines.push(format!("candidate 없음 {DRILL}"));
    }
    for row in rows
        .iter()
        .filter(|row| row["candidate"] != true && unstarted(row))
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
