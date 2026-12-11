//! `ac workspace look ENDPOINT KEY`: the human level-0 board as a short text.
//!
//! One line per item, each line naming the command that opens that part in
//! `ac workspace show` (progressive disclosure: pointers, not context). Every
//! number comes from the same `View` the human page draws from. Anything the
//! snapshot does not carry prints as unknown; a missing optional field never
//! fails the board.
//!
//! What the text carries (same source as the human level-0 page): decisions
//! with per-question respondent and waited, owed reply counts, goal lines,
//! standing conditions, waiting tasks and held work, active sessions,
//! unclosed rows (a terminal task whose session's pane the overlord shows as
//! one certain match), unknown rows (terminal and bound but no pane shown),
//! push device count, live panes and terminal openings.
//!
//! What the text omits on purpose and where it still is: question bodies,
//! options and grounds (in `.questions` and the thread); owed bodies (in
//! `.owed_replies`); boards, threads and comments (in `.boards`, `.threads`,
//! `.comments`); delivery receivers (in `.delivery`); promises, main brief,
//! retro, stats, schedules, wiki, links and repository zoom (in their own
//! `show` sections). Charts and images never ride in text; the installed
//! capture (`ac workspace look STORE DIR`) owns those pixels.
//!
//! Unclosed has no human-page value to match; it is a CLI definition (rows,
//! sessions and panes counted separately, never folded into one number).

use serde_json::Value;

/// The drill-down command for `jq_filter` against `ac workspace show`.
fn drill(endpoint: &str, credential: &str, jq_filter: &str) -> String {
    format!("ac workspace show {endpoint} {credential} | jq '{jq_filter}'")
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or("기록 없음").to_owned()
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn len(value: &Value) -> usize {
    array(value).len()
}

/// One `jq` drill per item, capped, with the counting line.
fn item_lines(
    lines: &mut Vec<String>,
    items: &[Value],
    endpoint: &str,
    credential: &str,
    jq_filter: &str,
    cap: usize,
    label: fn(&Value) -> String,
) {
    for (shown, item) in items.iter().enumerate() {
        if shown >= cap {
            break;
        }
        let mut line = label(item);
        line.push(' ');
        line.push_str(&drill(endpoint, credential, jq_filter));
        lines.push(line);
    }
    if items.len() > cap {
        lines.push(format!(
            "... {} more {}",
            items.len() - cap,
            drill(endpoint, credential, jq_filter)
        ));
    }
}

/// Waiting time in the Decisions page shape. Owner: Decisions.svelte `waited`.
/// Seconds use the existing `stats::seconds` RFC 3339 parser instead of a new
/// hand-rolled date path (minute edges can differ by at most one minute).
fn waited(since: &Value, observed: &Value) -> String {
    match (since.as_str(), observed.as_str()) {
        (Some(since), Some(now)) => {
            match (super::stats::seconds(since), super::stats::seconds(now)) {
                (Some(at), Some(at_now)) => {
                    let minutes = (at_now - at).max(0) / 60;
                    let days = minutes / 1440;
                    let hours = (minutes / 60) % 24;
                    if days != 0 {
                        format!("{days}d {hours}h")
                    } else if hours != 0 {
                        format!("{}h {}m", hours, minutes % 60)
                    } else {
                        format!("{minutes}m")
                    }
                }
                _ => "기록 없음".to_owned(),
            }
        }
        _ => "기록 없음".to_owned(),
    }
}

const TEXT_CAP: usize = 12;

/// Terminal phases as generated from Lean (`journal/generated.rs` `Phase`).
const TERMINAL: [&str; 2] = ["accepted", "cancelled"];

/// A thread bound to a task (the only threads that become item lines).
fn bound_task(thread: &Value) -> bool {
    !thread["session"].is_null() && thread["target"]["kind"].as_str() == Some("task")
}

/// Distinct sessions among rows.
fn sessions_of(rows: &[Value]) -> usize {
    let mut names: Vec<&str> = rows.iter().filter_map(|t| t["session"].as_str()).collect();
    names.sort_unstable();
    names.dedup();
    names.len()
}

/// Build the level-0 short text from one fetched `View` snapshot.
pub(super) fn board_lines(view: &Value, endpoint: &str, credential: &str) -> Vec<String> {
    let mut lines = vec![format!(
        "situation board viewer {} observed_at {} {}",
        text(&view["actor"]),
        text(&view["idle_offer"]["observed_at"]),
        drill(endpoint, credential, ".idle_offer")
    )];

    // Decisions and the questions behind them. `decisions` is viewer-scoped
    // (the Lean `decides` rule), so the raw question states ride beside it:
    // zero decisions with open questions is lawfully possible and visible.
    let questions = array(&view["questions"]);
    let current: Vec<&Value> = questions
        .iter()
        .filter(|q| q["current"].as_bool() == Some(true))
        .collect();
    let yours = current
        .iter()
        .filter(|q| q["state"].as_str() == Some("yours"))
        .count();
    let waiting = current
        .iter()
        .filter(|q| q["state"].as_str() == Some("waiting"))
        .count();
    lines.push(format!(
        "decisions {} questions current {} yours {} waiting {} {}",
        len(&view["decisions"]),
        current.len(),
        yours,
        waiting,
        drill(endpoint, credential, ".decisions")
    ));
    // One line per open question: who must answer and how long waited.
    // `questions` is never state-filtered, so a worker key still shows the
    // commander-owed question. Oldest first so the cap keeps the survivors.
    let observed = &view["idle_offer"]["observed_at"];
    let mut open_questions: Vec<Value> = current
        .iter()
        .map(|q| {
            let mut item = (*q).clone();
            item["__waited"] = Value::String(waited(&q["recorded_at"], observed));
            item
        })
        .collect();
    open_questions.sort_by(|a, b| {
        a["recorded_at"]
            .as_str()
            .unwrap_or("zzzz")
            .cmp(b["recorded_at"].as_str().unwrap_or("zzzz"))
    });
    item_lines(
        &mut lines,
        &open_questions,
        endpoint,
        credential,
        ".questions[] | select(.current)",
        TEXT_CAP,
        |q| {
            format!(
                "question {} respondent {} waited {}",
                text(&q["id"]),
                text(&q["respondent"]),
                text(&q["__waited"])
            )
        },
    );
    lines.push(format!(
        "owed replies {} {}",
        len(&view["owed_replies"]),
        drill(endpoint, credential, ".owed_replies")
    ));
    // Non-question viewer attention: threads needing the viewer without a
    // question (the page's `also` list beside decisions).
    let also: Vec<Value> = array(&view["threads"])
        .iter()
        .filter(|t| t["status"]["also_needs_me"].as_bool() == Some(true))
        .cloned()
        .collect();
    lines.push(format!(
        "needs me also {} {}",
        also.len(),
        drill(
            endpoint,
            credential,
            ".threads[] | select(.status.also_needs_me)"
        )
    ));
    item_lines(
        &mut lines,
        &also,
        endpoint,
        credential,
        ".threads[] | select(.status.also_needs_me)",
        TEXT_CAP,
        |t| {
            format!(
                "thread {} session {} {}",
                text(&t["id"]),
                text(&t["session"]),
                text(&t["status"]["label"])
            )
        },
    );

    // Goals and their conditions, one line per open goal.
    let goals = array(&view["goals"]);
    let open: Vec<&Value> = goals
        .iter()
        .filter(|g| g["closed"].as_bool() != Some(true))
        .collect();
    lines.push(format!(
        "goals open {} closed {} {}",
        open.len(),
        goals.len() - open.len(),
        drill(endpoint, credential, ".goals")
    ));
    item_lines(
        &mut lines,
        &open.iter().map(|v| (*v).clone()).collect::<Vec<_>>(),
        endpoint,
        credential,
        ".goals[] | select(.closed != true)",
        TEXT_CAP,
        |goal| {
            format!(
                "goal {} {} met {} work {}",
                text(&goal["mission"]),
                text(&goal["title"]),
                goal["met"].as_u64().unwrap_or(0),
                len(&goal["work"])
            )
        },
    );

    // Standing conditions needing attention or unknown.
    let conditions = array(&view["conditions"]);
    let attention = conditions
        .iter()
        .filter(|c| c["level"].as_str() == Some("attention"))
        .count();
    let unknown = conditions
        .iter()
        .filter(|c| c["level"].as_str() == Some("unknown"))
        .count();
    let ok = conditions
        .iter()
        .filter(|c| c["level"].as_str() == Some("ok"))
        .count();
    let open_conditions: Vec<Value> = conditions
        .iter()
        .filter(|c| c["level"].as_str() != Some("ok"))
        .cloned()
        .collect();
    lines.push(format!(
        "conditions attention {} unknown {} ok {} {}",
        attention,
        unknown,
        ok,
        drill(
            endpoint,
            credential,
            ".conditions | map(select(.level != \"ok\"))"
        )
    ));
    item_lines(
        &mut lines,
        &open_conditions,
        endpoint,
        credential,
        ".conditions[] | select(.level != \"ok\")",
        TEXT_CAP,
        |c| {
            format!(
                "condition {} {} since {}",
                text(&c["subject"]),
                text(&c["level"]),
                text(&c["since"])
            )
        },
    );

    // Blocked: waiting tasks from the journal phases.
    let tasks = array(&view["journal"]["tasks"]);
    let waiting_tasks: Vec<Value> = tasks
        .iter()
        .filter(|t| t["state"]["phase"].as_str() == Some("waiting"))
        .cloned()
        .collect();
    let held = len(&view["idle_offer"]["held"]);
    lines.push(format!(
        "blocked waiting_tasks {} held {} {}",
        waiting_tasks.len(),
        held,
        drill(
            endpoint,
            credential,
            ".journal.tasks | map(select(.state.phase == \"waiting\"))"
        )
    ));
    item_lines(
        &mut lines,
        &waiting_tasks,
        endpoint,
        credential,
        ".journal.tasks[] | select(.state.phase == \"waiting\")",
        TEXT_CAP,
        |t| format!("waiting {} {}", text(&t["id"]), text(&t["state"]["phase"])),
    );

    // Who does what: threads with an assigned session whose task has not
    // accepted or cancelled. `Session` has no closed flag, so liveness is
    // read from the binding plus the task phase.
    let threads = array(&view["threads"]);
    let phases: std::collections::HashMap<&str, &str> = tasks
        .iter()
        .filter_map(|t| {
            Some((
                t["id"].as_str()?,
                t["state"]["phase"].as_str().unwrap_or("기록 없음"),
            ))
        })
        .collect();
    let active: Vec<Value> = threads
        .iter()
        .filter(|thread| {
            bound_task(thread)
                && match phases.get(thread["target"]["id"].as_str().unwrap_or("")) {
                    Some(phase) => !TERMINAL.contains(phase),
                    None => true,
                }
        })
        .cloned()
        .collect();
    let active_sessions = sessions_of(&active);
    let registered = view["sessions"]
        .as_array()
        .map_or("기록 없음".to_owned(), |sessions| {
            sessions.len().to_string()
        });
    lines.push(format!(
        "sessions active {} threads {} sessions (bound, non-terminal task) registered {} {}",
        active.len(),
        active_sessions,
        registered,
        drill(endpoint, credential, ".sessions")
    ));
    item_lines(
        &mut lines,
        &active,
        endpoint,
        credential,
        ".threads[] | select(.session and .target.kind == \"task\")",
        TEXT_CAP,
        |thread| {
            format!(
                "thread {} session {} {}",
                text(&thread["id"]),
                text(&thread["session"]),
                text(&thread["status"]["label"])
            )
        },
    );

    // Push devices and overlord panes ride in the same snapshot; missing
    // stays unknown rather than failing the board.
    match view["push_devices"].as_u64() {
        Some(count) => lines.push(format!(
            "push devices {count} {}",
            drill(endpoint, credential, ".push_devices")
        )),
        None => lines.push(format!(
            "push devices 기록 없음 {}",
            drill(endpoint, credential, ".push_devices")
        )),
    }
    let panes_map = view["panes"].as_object();
    let openings = view["terminal_openings"]
        .as_array()
        .map_or("기록 없음".to_owned(), |openings| {
            openings.len().to_string()
        });
    match panes_map {
        // No map at all: observation is missing (overlord unset, fetch
        // failed, or the watch cache lapsed), never a claim of zero.
        None => {
            lines.push(format!(
                "sessions unclosed 기록 없음 (panes not observed) {}",
                drill(endpoint, credential, ".panes")
            ));
            lines.push(format!(
                "panes 기록 없음 terminal_openings {openings} {}",
                drill(endpoint, credential, "{panes, terminal_openings}")
            ));
        }
        Some(map) => {
            // Terminal and bound, split by whether the overlord shows one
            // certain pane for the session. Never fold absent into closed.
            let panes: std::collections::BTreeSet<&str> = map.keys().map(String::as_str).collect();
            let shown: std::collections::BTreeSet<&str> =
                map.values().filter_map(|v| v["pane"].as_str()).collect();
            let terminal_bound = |thread: &Value| {
                bound_task(thread)
                    && matches!(
                        phases.get(thread["target"]["id"].as_str().unwrap_or("")),
                        Some(p) if TERMINAL.contains(p)
                    )
            };
            let unclosed: Vec<Value> = threads
                .iter()
                .filter(|thread| {
                    terminal_bound(thread) && panes.contains(thread["id"].as_str().unwrap_or(""))
                })
                .cloned()
                .collect();
            let unknown: Vec<Value> = threads
                .iter()
                .filter(|thread| {
                    terminal_bound(thread) && !panes.contains(thread["id"].as_str().unwrap_or(""))
                })
                .cloned()
                .collect();
            lines.push(format!(
                "sessions unclosed {} threads {} sessions pane {} (terminal task, pane live) {}",
                unclosed.len(),
                sessions_of(&unclosed),
                shown.len(),
                drill(endpoint, credential, ".panes")
            ));
            item_lines(
                &mut lines,
                &unclosed,
                endpoint,
                credential,
                ".threads[] | select(.session and .target.kind == \"task\")",
                TEXT_CAP,
                |thread| {
                    format!(
                        "unclosed {} session {} {}",
                        text(&thread["target"]["id"]),
                        text(&thread["session"]),
                        text(&thread["id"])
                    )
                },
            );
            lines.push(format!(
                "sessions unclosed-unknown {} threads (terminal task, pane not shown) {}",
                unknown.len(),
                drill(endpoint, credential, ".panes")
            ));
            item_lines(
                &mut lines,
                &unknown,
                endpoint,
                credential,
                ".threads[] | select(.session and .target.kind == \"task\")",
                TEXT_CAP,
                |thread| {
                    format!(
                        "unknown {} session {} {}",
                        text(&thread["target"]["id"]),
                        text(&thread["session"]),
                        text(&thread["id"])
                    )
                },
            );
            let panes_line = format!("{} live ({} thread keys)", shown.len(), map.len());
            lines.push(format!(
                "panes {panes_line} terminal_openings {openings} {}",
                drill(endpoint, credential, "{panes, terminal_openings}")
            ));
        }
    }

    lines.push(format!(
        "omitted: question bodies, owed bodies, boards, delivery, promises, charts {}",
        drill(endpoint, credential, ".questions")
    ));
    lines
}
