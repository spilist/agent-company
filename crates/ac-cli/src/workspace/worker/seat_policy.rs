//! Ready-work ordering shared by the seat loop and peer offers.
use super::generated;
use serde_json::Value;

const VISIBLE_WORDS: &[&str] = &[
    "web",
    "svelte",
    "ui",
    "page",
    "board",
    "screen",
    "playwright",
    "css",
    "html",
];

fn visible_result(text: &str) -> bool {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| {
            VISIBLE_WORDS.contains(&token)
                || ["화면", "웹", "보드", "페이지", "스크린"]
                    .iter()
                    .any(|word| token.contains(word))
        })
}

fn priority(task: &Value) -> u64 {
    let revision = task["revisions"]
        .as_array()
        .and_then(|all| all.last())
        .unwrap_or(&Value::Null);
    let text = format!(
        "{} {}",
        revision["title"].as_str().unwrap_or(""),
        revision["requirements"].as_str().unwrap_or("")
    );
    generated::task_priority(visible_result(&text))
}

/// Visible screen results come first; equal priority keeps ascending task id order.
pub(super) fn sort_tasks(out: &mut [String], tasks: &[Value]) {
    out.sort_by(|a, b| {
        let find = |id: &str| {
            tasks
                .iter()
                .find(|task| task["id"].as_str() == Some(id))
                .map(priority)
                .unwrap_or(1)
        };
        let (pa, pb) = (find(a), find(b));
        if generated::priority_before(pa, pb) {
            std::cmp::Ordering::Less
        } else if generated::priority_before(pb, pa) {
            std::cmp::Ordering::Greater
        } else {
            a.cmp(b)
        }
    });
}

#[cfg(test)]
#[path = "seat_policy_tests.rs"]
mod tests;
