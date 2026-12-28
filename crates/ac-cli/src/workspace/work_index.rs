use super::Result;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

pub(super) fn run(page: usize, who: &[&str]) -> Result<()> {
    let snapshot = serde_json::from_reader(std::io::stdin().lock())?;
    print!("{}", index(&snapshot, page, who)?);
    Ok(())
}

fn rows(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "Incomplete workspace snapshot".into())
}

fn index(view: &Value, page: usize, who: &[&str]) -> Result<String> {
    let mut matches = rows(&view["sessions"])?.iter().filter(|s| match who {
        [id] => !id.is_empty() && s["id"] == *id,
        [engine, provider] => {
            !provider.is_empty() && s["engine"] == *engine && s["provider_session"] == *provider
        }
        _ => false,
    });
    let Some(actor) = matches
        .next()
        .and_then(|s| s["id"].as_str())
        .filter(|s| !s.is_empty() && matches.next().is_none())
    else {
        return Ok("Earlier work unknown. Check session identity.\n".into());
    };
    let mut groups = BTreeMap::new();
    let mut add = |kind: &'static str, row: &Value, target: &Value, task: bool| {
        let mut item = json!({"kind":kind,"id":row["id"]});
        item[if task { "task" } else { "thread" }] = target.clone();
        groups.entry(kind).or_insert_with(Vec::new).push((
            row["recorded_at"].as_str().unwrap_or_default().to_owned(),
            item,
        ));
    };
    let mut titles = BTreeMap::new();
    for task in rows(&view["journal"]["tasks"])? {
        let title = rows(&task["revisions"])?
            .last()
            .and_then(|r| r["title"].as_str())
            .unwrap_or_default();
        titles.insert(task["id"].as_str(), title);
        for row in rows(&task["reports"])?
            .iter()
            .filter(|r| r["actor"] == actor)
        {
            let kind = match row["outcome"].as_str() {
                Some("waiting") => "waiting",
                Some("delivered") => "delivered",
                Some("uncertain") => "uncertain",
                Some("returned") => "returned",
                _ => return Err("Unknown report outcome".into()),
            };
            add(kind, row, &task["id"], true);
        }
    }
    let threads: BTreeMap<_, _> = rows(&view["threads"])?
        .iter()
        .map(|t| (t["id"].as_str(), &t["target"]))
        .collect();
    let mut promises = HashSet::new();
    for kind in ["promise", "comment"] {
        for row in rows(&view[format!("{kind}s")])?
            .iter()
            .filter(|r| r["actor"] == actor)
        {
            if !promises.insert(row["id"].as_str()) {
                continue;
            }
            match threads.get(&row["thread"].as_str()) {
                Some(target) if target["kind"] == "task" => add(kind, row, &target["id"], true),
                _ => add(kind, row, &row["thread"], false),
            }
        }
    }
    if groups.is_empty() {
        return Ok("No matching records in this snapshot. Earlier work unknown.\n".into());
    }
    let mut out = String::new();
    for group in groups.values_mut() {
        group.sort_by_cached_key(|(at, item)| {
            std::cmp::Reverse((at.clone(), item["id"].to_string()))
        });
        if let Some((_, item)) = group.get_mut(page) {
            if let Some(title) = titles.get(&item["task"].as_str()) {
                item["title"] = title.chars().take(36).collect::<String>().into();
                if item.to_string().len() > 245 {
                    item.as_object_mut().unwrap().remove("title");
                }
            }
            let line = item.to_string();
            out.push_str(if line.len() <= 245 {
                &line
            } else {
                "Oversized record omitted."
            });
            out.push('\n');
        }
    }
    out.push_str(
        if groups.values().any(|g| g.len().saturating_sub(1) > page) {
            "More records. Increment page.\n"
        } else {
            "Last page in this snapshot.\n"
        },
    );
    Ok(out)
}

#[test]
fn lookup_keeps_tied_records_and_excludes_bodies_and_other_actors() {
    let mut snapshot = json!({
        "sessions":[{"id":"own","provider_session":"s","engine":"sample"}],
        "journal":{"tasks":[{"id":"task","revisions":[{"title":"old"},{"title":"new"}],
          "reports":[{"actor":"own","outcome":"waiting","id":"wait","summary":"private"}]}]},
        "threads":[{"id":"t","target":{"kind":"task","id":"task"}}],
        "promises":[{"id":"p","actor":"own","thread":"t","body":"private"}],
        "comments":[{"id":"p","actor":"own","thread":"t"},{"id":"a","actor":"own","thread":"t"},
                    {"id":"b","actor":"own","thread":"t"},{"id":"z","actor":"other","thread":"t"}]
    });
    let page = index(&snapshot, 0, &["sample", "s"]).unwrap();
    assert_eq!(page, index(&snapshot, 0, &["own"]).unwrap());
    assert_eq!(page.matches("\"new\"").count(), 3);
    assert!(page.contains("\"b\"") && page.contains("\"wait\"") && !page.contains("private"));
    assert!(index(&snapshot, 1, &["own"]).unwrap().contains("\"a\""));
    snapshot["sessions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"other","provider_session":"s","engine":"sample"}));
    assert!(
        index(&snapshot, 0, &["sample", "s"])
            .unwrap()
            .contains("unknown")
    );
}
