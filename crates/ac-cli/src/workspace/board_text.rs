//! `ac workspace look ENDPOINT KEY`: the human level-0 board as a short text.
//!
//! The header prints the full `ac workspace show ENDPOINT KEY | jq '...'` once;
//! each section summary ends with its quoted jq filter only (`'...'`), and item
//! lines under a summary are the part that drill opens (progressive
//! disclosure). Every number comes from the same `View` the human page draws
//! from. Unknown stays unknown and never fails the board.
//!
//! What it carries (same source as the human level-0 page): decisions with per-item respondent and waited, owed counts, goals, conditions, waiting
//! tasks, held work, active sessions (workers and main split), gate counts, installed state-build time (`perf`),
//! unclosed rows (terminal tasks, main excluded, pane shown), unknown rows, push devices, live panes, openings.
//!
//! What it omits and where: question and owed bodies (`.questions`,
//! `.owed_replies`), boards, threads, comments, delivery, promises,
//! main brief, retro, stats, schedules, wiki, links and charts (their own
//! `show` sections; the installed capture owns images and pixels).

use serde_json::Value;

/// The line-specific drill fragment: quoted jq filter only. The common
/// `ac workspace show ENDPOINT KEY | jq` is printed once in the header.
fn drill(jq_filter: &str) -> String {
    format!("'{jq_filter}'")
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

/// Item lines under a summary, capped. The summary carries the drill.
fn item_lines(
    lines: &mut Vec<String>,
    items: &[Value],
    jq_filter: &str,
    cap: usize,
    label: fn(&Value) -> String,
) {
    for (shown, item) in items.iter().enumerate() {
        if shown >= cap {
            break;
        }
        lines.push(label(item));
    }
    if items.len() > cap {
        lines.push(format!(
            "... {} more {}",
            items.len() - cap,
            drill(jq_filter)
        ));
    }
}

use super::board_time::waited;

const TEXT_CAP: usize = 12;

/// Terminal phases as generated from Lean (`journal/generated.rs` `Phase`).
const TERMINAL: [&str; 2] = ["accepted", "cancelled"];

const ACTIVE_JQ: &str = "[.journal.tasks[] | select(.state.phase == \"accepted\" or .state.phase == \"cancelled\") | .id] as $term | .threads[] | select(.session and .target.kind == \"task\" and (.target.id as $tid | $term | index($tid) | not))";
const UNCLOSED_JQ: &str = ".main_brief.main_session as $m | .panes as $panes | [.journal.tasks[] | select(.state.phase == \"accepted\" or .state.phase == \"cancelled\") | .id] as $term | .threads[] | select(.session and .target.kind == \"task\" and (.target.id as $tid | $term | index($tid)) and (.session != $m) and (.id as $th | $panes | has($th)))";
const UNKNOWN_JQ: &str = ".main_brief.main_session as $m | .panes as $panes | [.journal.tasks[] | select(.state.phase == \"accepted\" or .state.phase == \"cancelled\") | .id] as $term | .threads[] | select(.session and .target.kind == \"task\" and (.target.id as $tid | $term | index($tid)) and (.session != $m) and (.id as $th | $panes | has($th) | not))";
const UNKNOWN_NOPANES_JQ: &str = ".main_brief.main_session as $m | [.journal.tasks[] | select(.state.phase == \"accepted\" or .state.phase == \"cancelled\") | .id] as $term | .threads[] | select(.session and .target.kind == \"task\" and (.target.id as $tid | $term | index($tid)) and (.session != $m))";
const OMITTED_JQ: &str = ".questions, .owed_replies, .boards, .threads, .comments, .delivery, .promises, .retro, .main_brief, .stats, .schedules, .wiki, .links, .repositories";

/// A thread bound to a task (the only threads that become item lines).
fn bound_task(thread: &Value) -> bool {
    !thread["session"].is_null() && thread["target"]["kind"].as_str() == Some("task")
}

/// A bound task thread whose journal phase is terminal.
fn terminal_bound(phases: &std::collections::HashMap<&str, &str>, thread: &Value) -> bool {
    bound_task(thread)
        && matches!(phases.get(thread["target"]["id"].as_str().unwrap_or("")), Some(p) if TERMINAL.contains(p))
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
    let mut lines = vec![
        format!(
            "situation board viewer {} observed_at {}",
            text(&view["actor"]),
            text(&view["idle_offer"]["observed_at"])
        ),
        format!("show: ac workspace show {endpoint} {credential} | jq '...'"),
    ];

    // `decisions` is viewer-scoped, so raw question states ride beside it:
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
        drill(".decisions")
    ));
    // Per open question: respondent and waited. Never state-filtered, so a
    // worker key still sees the commander-owed question. Oldest first.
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
        ".questions[] | select(.current)",
        TEXT_CAP,
        |q| {
            format!(
                "question {} respondent {} state {} waited {}",
                text(&q["id"]),
                text(&q["respondent"]),
                text(&q["state"]),
                text(&q["__waited"])
            )
        },
    );
    lines.push(format!(
        "owed replies {} {}",
        len(&view["owed_replies"]),
        drill(".owed_replies")
    ));
    // Non-question attention: the page's `also` list beside decisions.
    let also: Vec<Value> = array(&view["threads"])
        .iter()
        .filter(|t| t["status"]["also_needs_me"].as_bool() == Some(true))
        .cloned()
        .collect();
    lines.push(format!(
        "needs me also {} {}",
        also.len(),
        drill(".threads[] | select(.status.also_needs_me)")
    ));
    item_lines(
        &mut lines,
        &also,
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
        drill(".goals")
    ));
    item_lines(
        &mut lines,
        &open.iter().map(|v| (*v).clone()).collect::<Vec<_>>(),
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
        drill(".conditions | map(select(.level != \"ok\"))")
    ));
    item_lines(
        &mut lines,
        &open_conditions,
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
        drill(".journal.tasks | map(select(.state.phase == \"waiting\"))")
    ));
    item_lines(
        &mut lines,
        &waiting_tasks,
        ".journal.tasks[] | select(.state.phase == \"waiting\")",
        TEXT_CAP,
        |t| {
            let id = text(&t["id"]);
            let title = t["revisions"]
                .as_array()
                .and_then(|revs| revs.last())
                .and_then(|rev| rev["title"].as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&id);
            if title == id {
                format!("waiting {id}")
            } else {
                format!("waiting {id} {title}")
            }
        },
    );
    // The verdict-giver reads which report failed the gate: the counts
    // carry the totals, and the named lines carry the reports.
    super::board_time::push_gate_lines(&mut lines, view, TEXT_CAP);

    let perf = super::perf::summary(view);
    lines.push(format!("state-build {perf} {}", drill(".perf")));

    // Who does what: bound threads whose task has not accepted/cancelled.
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
    // Main is the lifecycle owner; null fails closed as 기록 없음 below.
    let main_session = view["main_brief"]["main_session"]
        .as_str()
        .map(str::to_owned);
    let worker_active: Vec<Value> = active
        .iter()
        .filter(|t| t["session"].as_str() != main_session.as_deref())
        .cloned()
        .collect();
    let main_active: Vec<Value> = active
        .iter()
        .filter(|t| t["session"].as_str() == main_session.as_deref())
        .cloned()
        .collect();
    let registered = view["sessions"]
        .as_array()
        .map_or("기록 없음".to_owned(), |sessions| {
            sessions.len().to_string()
        });
    lines.push(format!(
        "active workers {} threads {} sessions, main {} threads {} sessions registered {} {}",
        worker_active.len(),
        sessions_of(&worker_active),
        main_active.len(),
        sessions_of(&main_active),
        registered,
        drill(ACTIVE_JQ)
    ));
    item_lines(&mut lines, &active, ACTIVE_JQ, TEXT_CAP, |thread| {
        format!(
            "thread {} session {} {}",
            text(&thread["id"]),
            text(&thread["session"]),
            text(&thread["status"]["label"])
        )
    });

    // Push devices and overlord panes ride in the snapshot; missing stays unknown.
    match view["push_devices"].as_u64() {
        Some(count) => lines.push(format!("push devices {count} {}", drill(".push_devices"))),
        None => lines.push(format!("push devices 기록 없음 {}", drill(".push_devices"))),
    }
    let panes_map = view["panes"].as_object();
    let openings = view["terminal_openings"]
        .as_array()
        .map_or("기록 없음".to_owned(), |openings| {
            openings.len().to_string()
        });
    // Unclosed means: terminal task, bound, pane shown, NOT main. Main's own
    // window (%87 live while main lives) is not a window to close, so main's
    // 82 old threads never count. Null main fails closed as 기록 없음.
    let main_known = main_session.is_some();
    match panes_map {
        // No map: observation is missing, never a claim of zero.
        None => {
            lines.push(format!(
                "sessions unclosed 기록 없음 (panes not observed) {}",
                drill(".panes")
            ));
            let not_shown = threads
                .iter()
                .filter(|thread| {
                    terminal_bound(&phases, thread)
                        && thread["session"].as_str() != main_session.as_deref()
                })
                .count();
            if main_known {
                lines.push(format!(
                    "sessions unknown {not_shown} threads (terminal task, pane not observed, main excluded) {}",
                    drill(UNKNOWN_NOPANES_JQ)
                ));
            } else {
                lines.push(format!(
                    "sessions unknown 기록 없음 (main unknown) {}",
                    drill(".main_brief.main_session")
                ));
            }
            lines.push(format!(
                "panes 기록 없음 terminal_openings {openings} {}",
                drill("{panes, terminal_openings}")
            ));
        }
        Some(map) => {
            // Terminal and bound, split by the certain pane; absent is never closed.
            let panes: std::collections::BTreeSet<&str> = map.keys().map(String::as_str).collect();
            let shown: std::collections::BTreeSet<&str> =
                map.values().filter_map(|v| v["pane"].as_str()).collect();
            let shown_of = |rows: &[Value]| {
                let mut set: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
                for row in rows {
                    let pane = row["id"].as_str().unwrap_or("");
                    if let Some(pane) = map.get(pane).and_then(|v| v["pane"].as_str()) {
                        set.insert(pane);
                    }
                }
                set.len()
            };
            // Exclude main (lifecycle owner). Main's window is alive because
            // main is alive; counting it would report 82 instead of 0/1.
            let unclosed: Vec<Value> = threads
                .iter()
                .filter(|thread| {
                    terminal_bound(&phases, thread)
                        && panes.contains(thread["id"].as_str().unwrap_or(""))
                        && thread["session"].as_str() != main_session.as_deref()
                })
                .cloned()
                .collect();
            let unknown: Vec<Value> = threads
                .iter()
                .filter(|thread| {
                    terminal_bound(&phases, thread)
                        && !panes.contains(thread["id"].as_str().unwrap_or(""))
                        && thread["session"].as_str() != main_session.as_deref()
                })
                .cloned()
                .collect();
            if main_known {
                lines.push(format!(
                    "sessions unclosed {} threads {} sessions pane {} (terminal task, pane live, main excluded) {}",
                    unclosed.len(),
                    sessions_of(&unclosed),
                    shown_of(&unclosed),
                    drill(UNCLOSED_JQ)
                ));
                for (shown, thread) in unclosed.iter().enumerate() {
                    if shown >= TEXT_CAP {
                        break;
                    }
                    let thread_id = thread["id"].as_str().unwrap_or("");
                    let pane = map
                        .get(thread_id)
                        .and_then(|v| v["pane"].as_str())
                        .unwrap_or("기록 없음");
                    lines.push(format!(
                        "unclosed {} session {} {} {}",
                        text(&thread["target"]["id"]),
                        text(&thread["session"]),
                        text(&thread["id"]),
                        pane
                    ));
                }
                if unclosed.len() > TEXT_CAP {
                    lines.push(format!(
                        "... {} more {}",
                        unclosed.len() - TEXT_CAP,
                        drill(UNCLOSED_JQ)
                    ));
                }
                lines.push(format!(
                    "sessions unknown {} threads (terminal task, pane not shown, main excluded) {}",
                    unknown.len(),
                    drill(UNKNOWN_JQ)
                ));
            } else {
                lines.push(format!(
                    "sessions unclosed 기록 없음 (main unknown) {}",
                    drill(".main_brief.main_session")
                ));
                lines.push(format!(
                    "sessions unknown 기록 없음 (main unknown) {}",
                    drill(".main_brief.main_session")
                ));
            }
            let panes_line = format!("{} live ({} thread keys)", shown.len(), map.len());
            lines.push(format!(
                "panes {panes_line} terminal_openings {openings} {}",
                drill("{panes, terminal_openings}")
            ));
        }
    }

    lines.push(format!(
        "omitted: bodies, boards, threads, comments, delivery, promises, main brief, retro, stats, schedules, wiki, links, charts {}",
        drill(OMITTED_JQ)
    ));
    lines
}
