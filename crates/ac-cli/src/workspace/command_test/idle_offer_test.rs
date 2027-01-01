use super::Workspace;
use serde_json::{Value, json};
use std::process::Command;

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

#[test]
fn only_free_work_is_offered_and_every_reader_names_what_holds_the_rest() {
    let resume_prefix = |task: &str| {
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
    let waiting = add_work(&w, &main, &mission, "Held diagnosis");
    w.apply(
        "take-held",
        "worker-a",
        json!({"operation":"take","task":waiting,"expected":w.basis_for(&waiting)}),
    );
    w.apply(
        "wait-held",
        "worker-a",
        json!({"operation":"wait","task":waiting,"expected":w.basis_for(&waiting),"sortie":"ws-take-held","reason":"The gate is blocked on CI","resume_when":"CI signal collected","uncertain":false,"commit":"a".repeat(40)}),
    );
    let asked = add_work(&w, &main, &mission, "Revised candidate");
    let view = w.show();
    let mut threads = view["threads"].as_array().unwrap().iter();
    let basis = &threads.find(|t| t["id"] == asked).unwrap()["basis"];
    w.apply("before-revision","commander",json!({"operation":"question","thread":asked,"basis":basis,"body":"Which scope?","options":[],"respondent":"commander","affects":[],"supersedes":null}));
    w.apply("new-scope","commander",json!({"operation":"revise","task":asked,"expected":w.basis_for(&asked),"title":"New scope","requirements":"Check the revised scope.","consumer":"commander","reason":"New evidence"}));
    assert_eq!(w.show()["questions"][0]["state"], "stale");
    let picked = w.apply(
        "take-first",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis_for("ws-request-task")}),
    );
    w.apply(
        "report-first",
        "worker-a",
        json!({"operation":"report","task":"ws-request-task","expected":w.basis_for("ws-request-task"),"sortie":picked["result"]["key"],"summary":"Delivered.","evidence":[{"reference":"test","observation":"Observed."}]}),
    );
    let read = |tag: &str| {
        let mut response = w.get("commander", "state", &[("if-none-match", tag)]);
        let tag = response.headers()["etag"].to_str().unwrap().to_owned();
        let body = response.body_mut().read_to_vec().unwrap();
        (response.status().as_u16(), tag, body)
    };
    let journal_frozen = w.hold_revision();
    let settled = || {
        let (_, tag, _) = read("none");
        assert_eq!(read(&tag).0, 304);
        tag
    };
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
    let owner = format!("{}2", resume_prefix(&in_slot));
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
    let peer = format!("{}3", resume_prefix(&on_peer));
    let ledger = register_peer(&w, &peer, &on_peer);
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
        let turn = turn(&view, task);
        assert_eq!(turn["next"], "hold");
        assert_eq!(turn["step"], next);
        let pool = held(&view, task).unwrap();
        assert_eq!(pool["kind"], kind);
        assert_eq!(pool["by"], *by);
        assert_eq!(pool["grounds"], *grounds);
        assert_eq!(pool["resume_when"], next);
    }
    assert_eq!(candidates(&view), vec![json!(free)]);
    let idle = &view["idle_offer"]["goals"][0];
    assert!(idle["idle_seconds"].is_u64());
    let mut tasks = view["journal"]["tasks"].as_array().unwrap().iter();
    let first = tasks.find(|t| t["id"] == "ws-request-task").unwrap();
    assert_eq!(idle["idle_since"], first["reports"][0]["recorded_at"]);
    let pool = held(&view, &waiting).unwrap();
    assert_eq!(pool["kind"], "waiting");
    assert_eq!(pool["grounds"], "The gate is blocked on CI");
    assert_eq!(pool["by"], "worker-a");
    assert_eq!(pool["resume_when"], "CI signal collected");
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
        let line = offered.next().unwrap_or_else(|| panic!("{text}"));
        assert!(
            line.starts_with(&format!("candidate {free} Independent work{note} idle ")),
            "{text}"
        );
        let revised = offered.next().unwrap_or_else(|| panic!("{text}"));
        assert!(
            revised.starts_with(&format!("candidate {asked} New scope{note} idle ")),
            "{text}"
        );
        assert!(offered.next().is_none(), "{text}");
        assert!(text.contains(&waiting), "{text}");
    }
    assert_eq!(work(&view, &free)["standing"], "Ready for pickup");
    assert!(work(&view, &free).get("start").is_none());
    assert!(held(&view, &free).is_none());
    let hold = |thread: &str, seconds: u64| json!({"operation":"hold","thread":thread,"seconds":seconds,"reason":"Wait for the gate"});
    drop(journal_frozen);
    w.apply("hold-slot", "commander", hold(&in_slot, 60));
    let both = w.show();
    let wait = "On hold until its recorded wait ends";
    assert_eq!(turn(&both, &in_slot)["step"], wait);
    let pool = held(&both, &in_slot).unwrap();
    assert_eq!(pool["kind"], "hold");
    assert_eq!(pool["grounds"], "Wait for the gate");
    assert_eq!(pool["by"], "commander");
    w.apply("release-slot", "commander", hold(&in_slot, 0));
    let side = w.apply("side", "commander", json!({"operation":"discuss","target":{"kind":"task","id":free},"body":"Aside.","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    w.apply("hold-side", "commander", hold(&side, 60));
    let aside = w.show();
    assert_eq!(candidates(&aside), vec![json!(free)]);
    assert_eq!(turn(&aside, &free)["next"], "take");
    w.apply("release-side", "commander", hold(&side, 0));
    let _journal = w.hold_revision();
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
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        let owner = format!("cron2-{}:1:claude", boot.trim());
        let claimed = slot(&["claim", project.to_str().unwrap(), &owner]);
        let tree = std::path::Path::new(claimed["tree"].as_str().unwrap());
        let mut turn = Command::new("sleep")
            .arg("600")
            .process_group(0)
            .spawn()
            .unwrap();
        let beside = tree.parent().unwrap();
        std::fs::write(beside.join("cron-wake.group"), turn.id().to_string()).unwrap();
        let marker = json!({"token":claimed["token"],"owner":owner,"boot":boot.trim(),"start":1,"phase":"starting","handed":in_slot,"before":[]});
        std::fs::write(beside.join("cron-wake.json"), marker.to_string()).unwrap();
        std::fs::write(tree.join("unsaved"), "keep").unwrap();
        let live = settled();
        let mut during = candidates(&w.show());
        turn.kill().unwrap();
        turn.wait().unwrap();
        during.sort_by_key(|v| v.as_str().unwrap().to_owned());
        let mut expected = vec![json!(free), json!(on_peer)];
        expected.sort_by_key(|v| v.as_str().unwrap().to_owned());
        assert_eq!(during, expected, "a live turn keeps only its own task");
        assert_eq!(
            read(&live).0,
            200,
            "an ended turn ends the conditional read"
        );
        let mut back = candidates(&w.show());
        back.sort_by_key(|v| v.as_str().unwrap().to_owned());
        assert_eq!(back, all, "an ended turn keeps its slot and no task");
    }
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
