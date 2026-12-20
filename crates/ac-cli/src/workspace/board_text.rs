//! `ac workspace look ENDPOINT KEY`: the human level-0 board as a short text.
//!
//! The header prints the full `ac workspace show ENDPOINT KEY | jq '...'` once;
//! each section summary ends with its quoted jq filter only (`'...'`), and item
//! lines under a summary are the part that drill opens (progressive
//! disclosure). Every number comes from the same `View` the human page draws
//! from. Unknown stays unknown and never fails the board.
//!
//! What it carries (same source as the human level-0 page): decisions with per-item respondent and waited, owed counts, goals and their
//! home summaries, conditions, open promise counts/ids/threads/deadlines/overdue flags, the recent accepted change, stalled flags,
//! blocked/waiting rows, waiting tasks, held work, active sessions (workers and main split), gate counts, installed state-build level
//! (`perf`; its hash stays in the drill), unclosed rows (terminal tasks, main excluded, pane shown), unknown rows, push devices, live panes, openings.
//!
//! What it omits and where: question and owed bodies (`.questions`,
//! `.owed_replies`), boards, threads, comments, delivery, promise bodies,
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
fn item_lines<T>(
    lines: &mut Vec<String>,
    items: &[T],
    jq_filter: &str,
    cap: usize,
    label: impl Fn(&T) -> String,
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

mod flow;
mod questions;

const TEXT_CAP: usize = 12;

const OMITTED_JQ: &str = ".questions, .owed_replies, .boards, .threads, .comments, .delivery, .promises[].body, .retro, .main_brief, .stats, .schedules, .wiki, .links, .repositories";

/// A thread bound to a task (the only threads that become item lines).
fn bound_task(thread: &Value) -> bool {
    !thread["session"].is_null() && thread["target"]["kind"].as_str() == Some("task")
}

/// Distinct sessions among rows.
fn sessions_of(rows: &[&Value]) -> usize {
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
    if !view["read"].is_null() {
        lines.push(format!("read recovered {}", view["read"]));
    }

    questions::append(&mut lines, view);
    let number = |v: &Value| {
        v.as_u64()
            .map_or_else(|| "기록 없음".to_owned(), |n| n.to_string())
    };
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

    if let Some(home) = view.get("home").and_then(Value::as_object) {
        flow::append(&mut lines, home.get("flow"));
        let promises = array(&home["promises"]);
        let overdue = promises
            .iter()
            .filter(|p| p["overdue"].as_bool() == Some(true))
            .count();
        lines.push(format!(
            "promises open {} overdue {} {}",
            promises.len(),
            overdue,
            drill(".promises[] | select(.status == \"open\")")
        ));
        item_lines(
            &mut lines,
            promises,
            ".promises[] | select(.status == \"open\")",
            TEXT_CAP,
            |promise| {
                format!(
                    "promise {} thread {} due {} overdue {}",
                    text(&promise["id"]),
                    text(&promise["thread"]),
                    text(&promise["deadline"]),
                    promise["overdue"].as_bool() == Some(true)
                )
            },
        );
        if let Some(recent) = home.get("recent").and_then(Value::as_object) {
            lines.push(format!(
                "recent {} thread {} at {} {}",
                text(&recent["title"]),
                text(&recent["thread"]),
                text(&recent["at"]),
                drill(".home.recent")
            ));
        }
        let stalled = &home["stalled"];
        if stalled["main_missing"].as_bool() == Some(true) {
            lines.push("stalled main missing (the company lead has no active receiver)".into());
        }
        if stalled["wip_full"].as_bool() == Some(true) {
            lines.push(format!(
                "stalled wip full {}/{} {}",
                number(&stalled["wip_open"]),
                number(&stalled["wip_limit"]),
                drill(".wip")
            ));
        }
        let attention = stalled["conditions_attention"].as_u64().unwrap_or(0);
        let unknown = stalled["conditions_unknown"].as_u64().unwrap_or(0);
        if attention + unknown > 0 {
            lines.push(format!(
                "stalled conditions attention {attention} unknown {unknown} {}",
                drill(".conditions | map(select(.level != \"ok\"))")
            ));
        }
        let blocked = array(&home["blocked"]);
        lines.push(format!(
            "blocked {} {}",
            blocked.len(),
            drill(".home.blocked")
        ));
        item_lines(&mut lines, blocked, ".home.blocked", TEXT_CAP, |row| {
            format!(
                "blocked {} {} {} thread {} since {} who {} main {} former {} reason {}",
                text(&row["state"]),
                text(&row["task"]),
                text(&row["title"]),
                text(&row["thread"]),
                text(&row["since"]),
                text(&row["who"]),
                row["main"].as_bool().unwrap_or(false),
                row["former"].as_bool().unwrap_or(false),
                text(&row["reason"])
            )
        });
    }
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
    if let Some(home_goals) = view
        .get("home")
        .and_then(|home| home.get("goals"))
        .and_then(Value::as_array)
    {
        item_lines(&mut lines, home_goals, ".home.goals", TEXT_CAP, |goal| {
            let last = goal
                .get("last")
                .and_then(Value::as_object)
                .map(|last| {
                    format!(
                        " last {} thread {}",
                        text(&last["title"]),
                        text(&last["thread"])
                    )
                })
                .unwrap_or_default();
            format!(
                "goal {} {} met {} of {} accepted working {} ready {} reported {} waiting {} held {} queued {} open {}{}",
                text(&goal["mission"]),
                text(&goal["title"]),
                goal["met"].as_u64().unwrap_or(0),
                goal["total"].as_u64().unwrap_or(0),
                goal["working"].as_u64().unwrap_or(0),
                goal["ready"].as_u64().unwrap_or(0),
                goal["reported"].as_u64().unwrap_or(0),
                goal["waiting"].as_u64().unwrap_or(0),
                goal["held"].as_u64().unwrap_or(0),
                goal["queued"].as_u64().unwrap_or(0),
                goal["open"].as_u64().unwrap_or(0),
                last
            )
        });
    } else {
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
    }

    let delivery = &view["push_delivery"];
    lines.push(format!(
        "push devices {} decision-enabled {} retrying {} uncertain {} rejected (all time) {} {}",
        number(&view["push_devices"]),
        number(&view["push_decisions"]),
        number(&delivery["retrying"]),
        number(&delivery["uncertain"]),
        number(&delivery["rejected"]),
        drill("{push_devices, push_decisions, push_delivery}")
    ));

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

    let tasks = array(&view["journal"]["tasks"]);
    if let Some(rows) = view["waiting"].as_array() {
        lines.push(format!("waiting {} {}", rows.len(), drill(".waiting")));
        item_lines(&mut lines, rows, ".waiting[]", TEXT_CAP, |row| {
            let session = row["session"].as_str().unwrap_or("Unassigned");
            if row["kind"] == "needs" {
                return format!("needs {} viewer {session}", text(&row["thread"]));
            }
            let role = if row["phase"] == "reported" {
                "judge"
            } else {
                "session"
            };
            format!(
                "{} {} {role} {session} {}",
                text(&row["phase"]),
                text(&row["task"]),
                text(&row["title"])
            )
        });
    } else {
        lines.push("waiting unknown (server did not supply the board list)".into());
    }
    lines.push(format!(
        "held {} {}",
        len(&view["idle_offer"]["held"]),
        drill(".idle_offer.held")
    ));
    // Summary and drills use the same phase vocabulary, even on a later snapshot.
    let finished = serde_json::json!(super::board::generated::finished_phases());
    let done = format!("(.state.phase as $p | {finished} | index($p))");
    let (closed, open): (Vec<_>, Vec<_>) = tasks
        .iter()
        .partition(|t| array(&finished).contains(&t["state"]["phase"]));
    super::board_time::push_gate_lines(&mut lines, &open, &done, TEXT_CAP);
    lines.push(format!(
        "state-build {} {}",
        text(&view["perf"]["level"]),
        drill(".perf")
    ));

    let ids: std::collections::HashSet<_> =
        closed.iter().filter_map(|t| t["id"].as_str()).collect();
    let (terminal, active): (Vec<_>, Vec<_>) = array(&view["threads"])
        .iter()
        .filter(|t| bound_task(t))
        .partition(|t| {
            t["target"]["id"]
                .as_str()
                .is_some_and(|id| ids.contains(id))
        });
    let bound = format!(
        r#"[.journal.tasks[] | select({done}) | .id] as $term | .threads[] | select(.session and .target.kind == "task")"#
    );
    let target = "(.target.id as $tid | $term | index($tid))";
    let active_jq = format!("{bound} | select({target} | not)");
    let main = view["main_brief"]["main_session"].as_str();
    let roles = if let Some(main) = main {
        let (own, workers): (Vec<_>, Vec<_>) =
            active.iter().copied().partition(|t| t["session"] == main);
        format!(
            "workers {} threads {} sessions, main {} threads {} sessions",
            workers.len(),
            sessions_of(&workers),
            own.len(),
            sessions_of(&own)
        )
    } else {
        format!(
            "{} threads {} sessions (main unknown)",
            active.len(),
            sessions_of(&active)
        )
    };
    let registered = view["sessions"]
        .as_array()
        .map_or("기록 없음".to_owned(), |s| s.len().to_string());
    lines.push(format!(
        "active {roles} registered {registered} {}",
        drill(&active_jq)
    ));
    item_lines(&mut lines, &active, &active_jq, TEXT_CAP, |thread| {
        format!(
            "thread {} session {} {}",
            text(&thread["id"]),
            text(&thread["session"]),
            text(&thread["status"]["label"])
        )
    });

    let panes = view["panes"].as_object();
    let openings = view["terminal_openings"]
        .as_array()
        .map_or("기록 없음".to_owned(), |s| s.len().to_string());
    // The main pane can outlive every task on it. Without its identity no other role is certain.
    if panes.is_none() {
        lines.push(format!(
            "sessions unclosed 기록 없음 (panes not observed) {}",
            drill(".panes")
        ));
    }
    if let Some(main) = main {
        let retired = terminal.into_iter().filter(|t| t["session"] != main);
        let other = format!(
            ".main_brief.main_session as $m | .panes as $panes | {bound} | select($m and .session != $m and {target})"
        );
        if let Some(map) = panes {
            fn key(t: &Value) -> &str {
                t["id"].as_str().unwrap_or("")
            }
            let (unclosed, unknown): (Vec<_>, Vec<_>) =
                retired.partition(|t| map.contains_key(key(t)));
            let pane = |t: &&Value| map[key(t)]["pane"].as_str();
            let shown: std::collections::BTreeSet<_> = unclosed.iter().filter_map(pane).collect();
            let present = "(.id as $th | $panes | has($th))";
            let visible = format!("{other} | select({present})");
            lines.push(format!("sessions unclosed {} threads {} sessions pane {} (terminal task, pane live, main excluded) {}",
                unclosed.len(), sessions_of(&unclosed), shown.len(), drill(&visible)));
            item_lines(&mut lines, &unclosed, &visible, TEXT_CAP, |t| {
                format!(
                    "unclosed {} session {} {} {}",
                    text(&t["target"]["id"]),
                    text(&t["session"]),
                    text(&t["id"]),
                    pane(t).unwrap_or("기록 없음")
                )
            });
            lines.push(format!(
                "sessions unknown {} threads (terminal task, pane not shown, main excluded) {}",
                unknown.len(),
                drill(&format!("{other} | select({present} | not)"))
            ));
        } else {
            lines.push(format!(
                "sessions unknown {} threads (terminal task, pane not observed, main excluded) {}",
                retired.count(),
                drill(&other)
            ));
        }
    } else {
        let source = drill(".main_brief.main_session");
        if panes.is_some() {
            lines.push(format!(
                "sessions unclosed 기록 없음 (main unknown) {source}"
            ));
        }
        lines.push(format!(
            "sessions unknown 기록 없음 (main unknown) {source}"
        ));
    }
    let observed = panes.map_or("기록 없음".to_owned(), |map| {
        let shown: std::collections::BTreeSet<_> =
            map.values().filter_map(|v| v["pane"].as_str()).collect();
        format!("{} live ({} thread keys)", shown.len(), map.len())
    });
    lines.push(format!(
        "panes {observed} terminal_openings {openings} {}",
        drill("{panes, terminal_openings}")
    ));
    let machines = view["seat"]["machines"]
        .as_array()
        .map_or("기록 없음".to_owned(), |list| list.len().to_string());
    let unknown = view["seat"]["unknown_skip"]
        .as_array()
        .filter(|list| !list.is_empty())
        .map(|list| {
            let names: Vec<_> = list.iter().filter_map(Value::as_str).collect();
            format!(" skip entries naming no machine: {}", names.join(", "))
        })
        .unwrap_or_default();
    // Where main looks before saying a machine cannot be reached: one reading, no guessed route.
    lines.push(format!(
        "machines {machines}{unknown} reach, panes, owners and CLI settings of each: ac workspace reach {endpoint} {credential} [HOST] (commander and main)"
    ));

    lines.push(format!(
        "omitted: bodies, boards, threads, comments, delivery, promise bodies, main brief, retro, stats, schedules, wiki, links, charts {}",
        drill(OMITTED_JQ)
    ));
    lines
}
