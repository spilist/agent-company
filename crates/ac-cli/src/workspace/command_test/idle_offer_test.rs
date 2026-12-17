use super::Workspace;
use serde_json::{Value, json};
use std::process::Command;

fn expected(w: &Workspace, task: &str) -> Value {
    w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap()["basis"]["task"]["expected"]
        .clone()
}

fn add_work(w: &Workspace, main: &str, mission: &str, title: &str) -> String {
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == main)
        .unwrap()["basis"]
        .clone();
    let key = title.to_ascii_lowercase().replace(' ', "-");
    w.apply(
        &format!("work-{key}"),
        "commander",
        json!({"operation":"work","thread":main,"basis":basis,"mission":mission,"mission_revision":1,"title":title,"requirements":"Do the work.","consumer":"commander","session":null}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn idle_worker_gets_the_free_candidate_and_the_held_diagnosis_is_not_reselected() {
    let w = Workspace::new();
    w.open();
    let view = w.show();
    let mission = view["journal"]["missions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let main = w.apply(
        "idle-thread",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Add work under the goal.","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let held = add_work(&w, &main, &mission, "Held diagnosis");
    // The held diagnosis is taken, then waits with its grounds and resume condition.
    let picked = w.apply(
        "take-held",
        "worker-a",
        json!({"operation":"take","task":held,"expected":expected(&w, &held)}),
    );
    w.apply(
        "wait-held",
        "worker-a",
        json!({"operation":"wait","task":held,"expected":expected(&w, &held),"sortie":picked["result"]["key"],"reason":"The gate is blocked on CI","resume_when":"CI signal collected","uncertain":false}),
    );
    let free = add_work(&w, &main, &mission, "Free candidate");
    // A second worker finishes its report, leaving the goal idle with the free work ready.
    let picked = w.apply(
        "take-first",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":expected(&w, "ws-request-task")}),
    );
    w.apply(
        "report-first",
        "worker-a",
        json!({"operation":"report","task":"ws-request-task","expected":expected(&w, "ws-request-task"),"sortie":picked["result"]["key"],"summary":"Delivered.","evidence":[{"reference":"test","observation":"Observed."}]}),
    );
    // A revision makes a question stale, but the predecessor still needs a new decision.
    let blocked = add_work(&w, &main, &mission, "Revised candidate");
    let view = w.show();
    let basis = &view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == blocked)
        .unwrap()["basis"];
    w.apply("before-revision","commander",json!({"operation":"question","thread":blocked,"basis":basis,"body":"Which scope?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    w.apply("new-scope","commander",json!({"operation":"revise","task":blocked,"expected":expected(&w,&blocked),"title":"New scope","requirements":"Check the revised scope.","consumer":"commander","reason":"New evidence"}));
    let view = w.show();
    assert_eq!(view["questions"][0]["state"], "stale");
    let offer = view["idle_offer"].clone();
    let goals = offer["goals"].as_array().unwrap();
    assert_eq!(goals.len(), 1);
    let candidates = goals[0]["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0]["task"], free);
    assert!(goals[0]["idle_seconds"].is_u64());
    let held_list = offer["held"].as_array().unwrap();
    assert_eq!(held_list.len(), 1);
    assert_eq!(held_list[0]["task"], held);
    assert_eq!(held_list[0]["grounds"], "The gate is blocked on CI");
    assert_eq!(held_list[0]["by"], "worker-a");
    assert_eq!(held_list[0]["resume_when"], "CI signal collected");
    // A thread hold on the free candidate removes it and records the releaser.
    w.apply(
        "hold-free",
        "commander",
        json!({"operation":"hold","thread":free,"seconds":60,"reason":"Wait for the gate"}),
    );
    let after = w.show()["idle_offer"].clone();
    assert!(after["goals"].is_null() || after["goals"].as_array() == Some(&vec![]));
    let held_list = after["held"].as_array().unwrap();
    assert_eq!(held_list.len(), 2);
    let held_free = held_list.iter().find(|item| item["task"] == free).unwrap();
    assert_eq!(held_free["grounds"], "Wait for the gate");
    assert_eq!(held_free["by"], "commander");
    // The home pulse reads the same hold: no one is told to take the held work.
    let board = w.show();
    let turn = board["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|goal| goal["pulse"]["turns"].as_array().unwrap())
        .find(|turn| turn["task"] == free)
        .unwrap();
    assert_eq!(turn["next"], "hold");
    assert_eq!(
        turn["step"],
        "Respect the recorded wait and check its release"
    );
    // The held diagnosis stays held: offering did not clear it and it is not a candidate.
    let held_phase = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == held)
        .unwrap()["state"]["phase"]
        .clone();
    assert_eq!(held_phase, "waiting");
    // The same facts appear in one situation-board place from the terminal.
    let text = look(&w, &w.directory.path().join("empty"), "3");
    assert!(text.contains(&free), "{text}");
    assert!(text.contains(&held), "{text}");
    assert!(text.contains("empty slots 3 of 3"), "{text}");
}

fn look(w: &Workspace, slots: &std::path::Path, count: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look", &w.endpoint])
        .arg(w.credential("commander"))
        .env("AC_SLOTS", slots)
        .env("AC_SLOT_COUNT", count)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

/// 12/16 operation: the seat refused two ready tasks as already held (an earlier start's slot
/// and a peer registration) while the home and the idle offer listed both for pickup.
#[test]
fn ready_work_an_earlier_start_holds_is_offered_nowhere_and_every_reader_names_its_holder() {
    // A start of a task is named for it, as `resume::prefix` names it.
    let prefix = |task: &str| {
        use sha2::{Digest, Sha256};
        let hash: String = Sha256::digest(task.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("ar-{}-", &hash[..16])
    };
    let w = Workspace::new();
    w.open();
    let mission = w.show()["journal"]["missions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let main = w.apply(
        "hold-thread",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Add work under the goal.","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let in_slot = add_work(&w, &main, &mission, "Slot held");
    let on_peer = add_work(&w, &main, &mission, "Peer held");
    let free = add_work(&w, &main, &mission, "Independent work");
    let picked = w.apply(
        "take-first",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":expected(&w, "ws-request-task")}),
    );
    w.apply(
        "report-first",
        "worker-a",
        json!({"operation":"report","task":"ws-request-task","expected":expected(&w, "ws-request-task"),"sortie":picked["result"]["key"],"summary":"Delivered.","evidence":[{"reference":"test","observation":"Observed."}]}),
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let read = |tag: &str| {
        let mut response = agent
            .get(format!("{}/api/state", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("if-none-match", tag)
            .call()
            .unwrap();
        let tag = response.headers()["etag"].to_str().unwrap().to_owned();
        let body = response.body_mut().read_to_vec().unwrap();
        (response.status().as_u16(), tag, body)
    };
    // Only the slot, worker record and peer ledger may change during these comparisons.
    let journal = w.hold_revision();
    let settled = || {
        let (_, tag, _) = read("none");
        assert_eq!(read(&tag).0, 304);
        tag
    };
    // An earlier start of the first task keeps a slot on the controller, as `ac slot` records it.
    let root = w.directory.path();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    for args in [
        &["init", "--quiet"][..],
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=",
            "commit",
            "--quiet",
            "--allow-empty",
            "--message",
            "First",
        ],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&project)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let owner = format!("{}2", prefix(&in_slot));
    let slot = |args: &[&str]| -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .arg("slot")
            .args(args)
            .env("AC_SLOTS", root.join("controller-slots"))
            .env("AC_SLOT_COUNT", "5")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let before = settled();
    let claimed = slot(&["claim", project.to_str().unwrap(), &owner]);
    let tree = std::path::Path::new(claimed["tree"].as_str().unwrap());
    std::fs::create_dir_all(tree.join(".worker")).unwrap();
    std::fs::write(
        tree.join(".worker/worker.json"),
        json!({"task":in_slot,"started":1_797_292_183}).to_string(),
    )
    .unwrap();
    // A peer registered for the second task, in the controller's peer ledger.
    let peer = format!("{}3", prefix(&on_peer));
    let ledger = register_peer(&w, &peer, &on_peer);
    // The ledgers are outside the journal; the conditional read still sees them change.
    assert_eq!(read(&before).0, 200);
    let since = "2026-12-14 23:49:43 UTC";
    let slot_grounds = format!("slot_held {in_slot}: {owner} in slot 1 since {since}");
    let peer_grounds = format!("peer_held {on_peer}: {peer} on peer-host since {since}");
    let view = w.show();
    let work = |view: &Value, task: &str| {
        view["goals"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["work"].as_array().unwrap())
            .find(|w| w["task"] == task)
            .unwrap()
            .clone()
    };
    let held = |view: &Value, task: &str| {
        view["idle_offer"]["held"]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["task"] == task)
            .cloned()
    };
    let candidates = |view: &Value| -> Vec<Value> {
        view["idle_offer"]["goals"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| {
                g["candidates"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c["task"].clone())
            })
            .collect()
    };
    // One observation: the journal keeps each ready; the home, the pool and the next action agree per task.
    for (task, kind, by, grounds, next, place) in [
        (
            &in_slot,
            "slot",
            &owner,
            &slot_grounds,
            format!("{owner} takes it, or main releases slot 1"),
            format!("{owner} in slot 1 since {since}"),
        ),
        (
            &on_peer,
            "peer",
            &peer,
            &peer_grounds,
            format!("{peer} on peer-host takes it, or its reservation finishes"),
            format!("{peer} on peer-host since {since}"),
        ),
    ] {
        let row = work(&view, task);
        assert_eq!(row["phase"], "ready");
        assert_eq!(
            row["standing"],
            format!("Held by an earlier start · {place}")
        );
        assert_eq!(
            row["start"],
            json!({"kind":kind,"by":by,"grounds":grounds,"next":next})
        );
        let turn = view["goals"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|goal| goal["pulse"]["turns"].as_array().unwrap())
            .find(|turn| turn["task"] == *task)
            .unwrap();
        assert_eq!(turn["next"], "hold");
        assert_eq!(turn["step"], next);
        let pool = held(&view, task).unwrap();
        assert_eq!(pool["kind"], kind);
        assert_eq!(pool["by"], *by);
        assert_eq!(pool["grounds"], *grounds);
        assert_eq!(pool["resume_when"], next);
    }
    assert_eq!(candidates(&view), vec![json!(free)]);
    // Slot 1 is taken. Four remembered openings can be outside the CLI's limit.
    let local = root.join("controller-slots");
    let damaged = root.join("unreadable");
    std::fs::create_dir(&damaged).unwrap();
    std::fs::write(damaged.join("state.json"), "{").unwrap();
    for (dir, cap, count, note) in [
        (
            &local,
            "1",
            "0 of 1",
            " withheld: no empty slot for this CLI",
        ),
        (&damaged, "1", "unknown", " (local capacity unknown)"),
        (&local, "5", "4 of 5", ""),
    ] {
        let text = look(&w, dir, cap);
        assert!(text.contains(&format!("empty slots {count}")), "{text}");
        let mut offered = text.lines().filter(|l| l.starts_with("candidate "));
        let line = offered.next().unwrap();
        assert!(
            line.starts_with(&format!("candidate {free} Independent work{note} idle ")),
            "{line}"
        );
        assert!(offered.next().is_none());
    }
    assert_eq!(work(&view, &free)["standing"], "Ready for pickup");
    assert!(work(&view, &free).get("start").is_none());
    assert!(held(&view, &free).is_none());
    let turn = |view: &Value, task: &str| {
        view["goals"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|goal| goal["pulse"]["turns"].as_array().unwrap())
            .find(|turn| turn["task"] == task)
            .unwrap()
            .clone()
    };
    let hold = |thread: &str, seconds: u64| json!({"operation":"hold","thread":thread,"seconds":seconds,"reason":"Wait for the gate"});
    // Holds are journal writes; the comparisons below resume without any.
    drop(journal);
    // A hold on the task's own conversation wins over the earlier start on every reader.
    w.apply("hold-slot", "commander", hold(&in_slot, 60));
    let both = w.show();
    let wait = "Respect the recorded wait and check its release";
    assert_eq!(turn(&both, &in_slot)["step"], wait);
    assert_eq!(held(&both, &in_slot).unwrap()["kind"], "hold");
    w.apply("release-slot", "commander", hold(&in_slot, 0));
    // A hold on another conversation about the task holds nothing, on the pool as on the home.
    let side = w.apply("side", "commander", json!({"operation":"discuss","target":{"kind":"task","id":free},"body":"Aside.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("hold-side", "commander", hold(&side, 60));
    let aside = w.show();
    assert_eq!(candidates(&aside), vec![json!(free)]);
    assert_eq!(turn(&aside, &free)["next"], "take");
    w.apply("release-side", "commander", hold(&side, 0));
    let _journal = w.hold_revision();
    // A start rewrites its worker record without a journal write; the conditional read sees it.
    let held_tag = settled();
    std::fs::write(
        tree.join(".worker/worker.json"),
        json!({"task":in_slot,"started":1_797_292_184}).to_string(),
    )
    .unwrap();
    assert_eq!(
        read(&held_tag).0,
        200,
        "a rewritten worker record ends the conditional read"
    );
    // The peer's reservation finishes and the slot is released: each task returns to pickup.
    let held_tag = settled();
    ledger
        .execute(
            "UPDATE peer_starts SET state='finished' WHERE name=?1",
            [&peer],
        )
        .unwrap();
    assert_eq!(
        read(&held_tag).0,
        200,
        "a finished reservation ends the conditional read"
    );
    let peer_tag = settled();
    slot(&["release", claimed["token"].as_str().unwrap(), "--discard"]);
    assert_eq!(
        read(&peer_tag).0,
        200,
        "a released slot ends the conditional read"
    );
    let view = w.show();
    let mut back = candidates(&view);
    back.sort_by_key(|v| v.as_str().unwrap().to_owned());
    let mut all = vec![json!(in_slot), json!(on_peer), json!(free)];
    all.sort_by_key(|v| v.as_str().unwrap().to_owned());
    assert_eq!(back, all);
    for task in [&in_slot, &on_peer] {
        assert_eq!(work(&view, task)["standing"], "Ready for pickup");
        assert!(held(&view, task).is_none());
    }
    // A slot record that cannot be read leaves every ready task unread, never free, and the board still answers.
    let record = root.join("controller-slots/state.json");
    let kept = std::fs::read(&record).unwrap();
    std::fs::write(&record, "{").unwrap();
    let view = w.show();
    assert!(candidates(&view).is_empty());
    for task in [&in_slot, &on_peer, &free] {
        assert_eq!(work(&view, task)["standing"], "Start holdings unread");
        let pool = held(&view, task).unwrap();
        assert_eq!(pool["kind"], "unread");
        assert!(
            pool["grounds"]
                .as_str()
                .unwrap()
                .starts_with("start holdings unread: ")
        );
    }
    std::fs::write(&record, kept).unwrap();
    assert_eq!(candidates(&w.show()).len(), 3);
}

pub(super) fn register_peer(w: &Workspace, peer: &str, task: &str) -> rusqlite::Connection {
    let ledger = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    ledger.execute_batch("CREATE TABLE IF NOT EXISTS peer_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, host TEXT NOT NULL, expected TEXT NOT NULL, generation INTEGER NOT NULL, reserved_at INTEGER NOT NULL, agent TEXT, state TEXT NOT NULL CHECK(state IN ('reserved','registered','finished'))) STRICT;").unwrap();
    ledger
        .execute(
            "INSERT INTO peer_starts VALUES(?1,?2,'peer-host','{}',1,1797292183,'codex','registered')",
            [peer, task],
        )
        .unwrap();
    ledger
}
