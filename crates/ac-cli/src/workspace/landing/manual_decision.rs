//! The installation decision read from the landing decision view; the rules are in Landing.lean.
use super::{Result, generated, rows, screens};
use serde_json::{Value, json};

/// Whether the commander's linked answer to `q` chose exactly `option`, directly or by recognition.
fn commander_chose(comments: &[&Value], q: &Value, option: &str) -> bool {
    q["state"] == "answered"
        && comments.iter().any(|c| {
            c["actor"] == "commander"
                && c["id"] == q["answer"]
                && (if q["recognition"].is_null() {
                    c["body"] == option
                } else {
                    q["recognition"]["choice"] == option
                        && c["amended"].is_null()
                        && c["source"]["snapshot"].is_string()
                        && c["source"]["snapshot"] == q["recognition"]["digest"]
                })
        })
}

/// The install option a question offers, `Install <commit>`, if any.
fn install_option(q: &Value) -> Result<Option<&str>> {
    Ok(rows(q, "options")?.iter().find_map(|o| {
        o.as_str()
            .filter(|o| o.strip_prefix("Install ").is_some_and(super::oid))
    }))
}

pub(in crate::workspace::landing) fn decision_for(
    view: &Value,
    task: &str,
    report: &Value,
    screens: &Value,
    requested: bool,
    head: &str,
) -> Result<bool> {
    Ok(installation(view, task, report, screens, requested, head)?.clear)
}

pub(in crate::workspace::landing) struct Installation {
    pub clear: bool,
    pub approved: bool,
    pub needs_main: bool,
}

pub(in crate::workspace::landing) fn installation(
    view: &Value,
    task: &str,
    report: &Value,
    screens: &Value,
    requested: bool,
    head: &str,
) -> Result<Installation> {
    let target = json!({"kind":"task","id":task});
    let comments: Vec<_> = rows(view, "comments")?
        .iter()
        .filter(|c| c["thread"] == task)
        .collect();
    let comment = |id: &Value| comments.iter().find(|c| c["id"] == *id);
    let questions = rows(view, "questions")?;
    let mut pending = false;
    let mut unsettled = false;
    let mut held = None;
    let mut commander = None;
    let mut main = None;
    let expected = format!("Install {head}");
    for q in questions {
        let direct = q["thread"] == task;
        let related = direct || rows(q, "affects")?.contains(&target);
        if !related {
            continue;
        }
        let superseded = !q["superseded_by"].is_null();
        let for_commander = q["respondent"] == "commander";
        pending |= generated::blocks_landing(
            related,
            superseded,
            q["answer"].is_null(),
            q["current"] == true,
            q["state"] == "mending",
        );
        let same = direct && q["basis"]["task"]["report"] == report["id"];
        // Only the commander settles a commander question: a withdrawal by anyone else, or a
        // replacement that does not ask the same report's exact install option, leaves it in force.
        let successor = questions.iter().find(|n| n["id"] == q["superseded_by"]);
        let settled = q["withdrawal"]["actor"] == "commander"
            || successor.is_some_and(|n| {
                let original = install_option(q).ok().flatten();
                generated::carried_by(
                    n["respondent"] == "commander",
                    original.is_some(),
                    original.is_some()
                        && install_option(n).ok().flatten() == original
                        && n["basis"]["task"]["report"] == q["basis"]["task"]["report"],
                )
            });
        unsettled |= generated::commander_unsettled(
            for_commander,
            related,
            !q["answer"].is_null(),
            settled,
            same,
            q["withdrawal"].is_null() || q["state"] == "mending",
        );
        let offered = if direct { install_option(q)? } else { None };
        if let Some(option) = offered {
            held = generated::latest_decision(
                held,
                true,
                false,
                for_commander && !q["answer"].is_null(),
                true,
                commander_chose(&comments, q, option),
            );
        }
        let offers = same && offered == Some(expected.as_str());
        // AcLanding.ineligible_question_keeps_earlier. Cross-thread holds and
        // older commander decisions above still apply to this task.
        if !offers || superseded {
            continue;
        }
        let shown = screens::illustrated(screens, q);
        // An open or stale install question still counts as not approved, unless the commander withdrew it.
        commander = generated::latest_decision(
            commander,
            same,
            superseded,
            for_commander && q["withdrawal"]["actor"] != "commander",
            offers,
            shown && commander_chose(&comments, q, &expected),
        );
        let asked = comment(&q["id"]);
        let answer = comment(&q["answer"]).filter(|c| {
            q["state"] == "answered" && c["actor"] == q["respondent"] && c["amended"].is_null()
        });
        let quiet = asked
            .and_then(|a| a["sequence"].as_i64())
            .is_some_and(|at| {
                !comments.iter().any(|c| {
                    c["actor"] == "commander" && c["sequence"].as_i64().is_none_or(|n| n > at)
                })
            });
        let eligible = !for_commander
            && answer.is_some()
            && generated::main_eligible(
                q["actor"] == q["respondent"],
                asked.is_some_and(|c| c["main_at_write"] == true),
                answer.is_some_and(|c| c["main_at_write"] == true),
                q["grounds"].as_str().is_some_and(|g| !g.trim().is_empty()),
                quiet,
            );
        main = generated::latest_decision(
            main,
            same,
            superseded,
            eligible,
            offers,
            shown && answer.is_some_and(|c| c["body"] == expected.as_str()),
        );
    }
    let screen = screens::changed(screens).unwrap_or(false);
    let held = held == Some(false);
    Ok(Installation {
        approved: generated::install_decision(commander, held || unsettled, main) == Some(true),
        clear: generated::install_clear(
            pending, screen, requested, held, unsettled, commander, main,
        ),
        needs_main: generated::needs_main_install(
            pending, screen, requested, held, unsettled, commander, main,
        ),
    })
}
