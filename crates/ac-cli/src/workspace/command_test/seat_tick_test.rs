use super::Workspace;
use super::delivery::worker::{AGENT, STARTER};
use super::delivery::{Overlord, pane, until};
use super::seat_loop;
use serde_json::{Value, json};
use std::{os::unix::fs::PermissionsExt, path::Path, process::Command};

const TASK: &str = "ws-request-task";
#[test]
fn the_controller_starts_one_worker_for_a_ready_task_and_it_reports_without_main() {
    discovery::pickup("codex", false);
}

#[path = "seat_idle_loop.rs"]
mod idle_loop;

#[path = "seat_discovery.rs"]
pub(crate) mod discovery;

#[path = "go_profiles.rs"]
mod go_profiles;

#[path = "codex_profile.rs"]
mod codex_profile;

#[path = "codex_default.rs"]
mod codex_default;
#[path = "codex_paths.rs"]
mod codex_paths;

fn pickup_through(
    cli: &str,
    discover: bool,
    before_enable: impl FnOnce(&mut Workspace, &Overlord),
    before_enter: impl FnOnce(&Path, &Overlord, &Value),
) {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    if discover {
        discovery::install(&root, &stand, cli);
    }
    w.start();
    seat_loop::ready_task(&w);
    w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}),
    );
    let cwd = if discover {
        root.join("slots/1/tree")
    } else {
        root.join("slots/1")
    };
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":cwd}),
    )]);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(
        stand.posts(201).is_empty(),
        "a disabled loop starts nothing"
    );
    before_enable(&mut w, &stand);
    if w.show()["seat"]["enabled"] == false {
        seat_loop::enable(&w);
    }
    let (_created, record) = super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["agent"], cli);
    assert_eq!(record["resume_report"], Value::Null);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(stand.posts(201).len(), 1, "one window only");
    let entered = super::delivery::worker_helpers::worker_entry(&stand);
    let entry_name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    let worker_files = root.join("slots/1/tree/.worker/.ac");
    if discover {
        before_enter(&root, &stand, &record);
        discovery::enter(&root, &root, cli, &entry_name);
        w.stop();
        return;
    }
    std::fs::write(worker_files.join("agent"), "123").unwrap();
    stand.set(vec![pane(
        "%5",
        "codex",
        "native-seat",
        "running",
        json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}),
    )]);
    until("worker registration", || {
        w.credential(&entry_name).exists().then_some(())
    });
    w.apply(
        "seat-take",
        &entry_name,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    let taken = w.show();
    let row = taken["seat"]["machines"][0]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|agent| agent["name"] == "codex")
        .unwrap();
    assert_eq!(row["pickup"], "unobserved");
    let task = taken["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    assert_eq!(task["state"]["phase"], "running");
    let latest = task["sorties"].as_array().unwrap().last().unwrap();
    assert_eq!(latest["owner"], entry_name);
    let sortie = &latest["id"];
    w.apply(
        "seat-report",
        &entry_name,
        json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Seat loop started me and I reported.","evidence":[{"reference":"fixture","observation":"One loop start reported"}]}),
    );
    let reported = w.show();
    let codex = reported["seat"]["machines"][0]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|agent| agent["name"] == "codex")
        .unwrap();
    assert_eq!(codex["pickup"], "in_use", "{codex}");
    assert_eq!(codex["last"]["task"], TASK);
    assert_eq!(
        reported["journal"]["tasks"][0]["state"]["phase"],
        "reported"
    );
    w.stop();
    for missing in ["key", "target"] {
        std::fs::write(root.join("seat-missing"), missing).unwrap();
        w.start();
        let paused = w.show();
        assert_eq!(paused["seat"]["enabled"], true);
        let row = paused["seat"]["machines"][0]["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|agent| agent["name"] == "codex")
            .unwrap();
        assert_eq!(row["last"]["task"], TASK);
        assert_eq!(row["pickup"], "unobserved", "{missing}");
        w.stop();
    }
}

#[test]
fn a_momentary_cli_outage_refunds_instead_of_sunsetting_the_task() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let project = seat_loop::project(&root);
    let agents = root.join("agents.json");
    std::fs::write(
        &agents,
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":false}])
            .to_string(),
    )
    .unwrap();
    // A claim that skips an unpreparable slot 1 adds its note after the tick's own reason; the
    // outage's ticks fail before claiming, so the note stays until the reason is read.
    let first = root.join("slots/1");
    std::fs::create_dir_all(&first).unwrap();
    std::fs::set_permissions(&first, PermissionsExt::from_mode(0o500)).unwrap();
    let slot = |args: &[&str]| -> Value {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
        command
            .arg("slot")
            .args(args)
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_SLOT_COUNT", "5");
        serde_json::from_slice(&command.output().unwrap().stdout).unwrap()
    };
    let probe = slot(&["claim", project.to_str().unwrap(), "probe"]);
    assert_eq!(probe["slot"], 2);
    slot(&["release", probe["token"].as_str().unwrap(), "--discard"]);
    std::fs::set_permissions(&first, PermissionsExt::from_mode(0o700)).unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    seat_loop::enable(&w);
    std::thread::sleep(std::time::Duration::from_secs(7));
    assert!(stand.posts(201).is_empty(), "no window during the outage");
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    let (count, backoff, cooldown): (i64, String, String) = db
        .query_row(
            "SELECT count, datetime(deadline,'unixepoch'),
                    datetime(json_extract(value,'$.deadline'),'unixepoch')
             FROM attempts JOIN retry_after USING(task)
             JOIN seat_state ON key='backoff:' || task WHERE task=?1",
            [TASK],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(count, 0, "pre-slot failure refunded");
    let view = w.show();
    let reason = view["seat"]["reason"].as_str().unwrap();
    assert!(
        reason.starts_with(&format!("backoff until {backoff} UTC · {TASK} (at "))
            || reason.starts_with(&format!(
                "cooldown until {cooldown} UTC · {TASK} after: No "
            )),
        "waiting names its deadline and the failure behind it: {reason}"
    );
    assert!(
        reason.ends_with(" UTC). Slot 1 failed its last preparation"),
        "{reason}"
    );
    std::fs::write(
        &agents,
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":77,"started":5,"cwd":root.join("slots/1")}),
    )]);
    let (created, _record) = super::delivery::worker_helpers::worker_record(&stand, TASK);
    assert!(
        !created["record"].as_str().unwrap().is_empty(),
        "same task starts after the outage heals"
    );
    let reason = w.show()["seat"]["reason"].as_str().unwrap().to_owned();
    assert!(!reason.contains("failed its last preparation"), "{reason}");
    w.apply(
        "seat-skip",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["codex"],"reason":"Skip Codex","expected":1}),
    );
    let mirrored = until("skip mirror", || {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&agents).ok()?).ok()?;
        (value[0]["enabled"] == false).then_some(value)
    });
    assert_eq!(
        mirrored[0]["enabled"], false,
        "skip mirrored to enabled flag"
    );
    w.stop();
}

#[test]
fn an_unskipped_cli_returns_after_a_failed_file_replacement() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    let agents = root.join("agents.json");
    std::fs::write(
        &agents,
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let _stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    w.apply(
        "seat-skip",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":["codex"],"reason":"Skip Codex","expected":0}),
    );
    until("skip mirror", || {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&agents).ok()?).ok()?;
        (value[0]["enabled"] == false).then_some(value)
    });
    std::fs::create_dir(root.join("agents.json.tmp")).unwrap();
    w.apply(
        "seat-unskip",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Unskip","expected":1}),
    );
    until("skip error recorded", || {
        w.show()["seat"]["reason"]
            .as_str()
            .unwrap_or("")
            .starts_with("skip_error")
            .then_some(())
    });
    let skip: String = rusqlite::Connection::open(w.store.join("worker-resume.sqlite"))
        .unwrap()
        .query_row("SELECT value FROM seat_state WHERE key='skip'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(skip.contains("codex"), "restore value kept: {skip}");
    std::fs::remove_dir(root.join("agents.json.tmp")).unwrap();
    until("restore mirror", || {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&agents).ok()?).ok()?;
        (value[0]["enabled"] == true).then_some(value)
    });
    w.stop();
}

#[test]
fn overloaded_local_seat_defers_starts_with_a_visible_reason() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    std::fs::write(root.join("loadavg"), "125.50 100.00 80.00 1/100 1\n").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    seat_loop::ready_task(&w);
    seat_loop::enable(&w);
    let view = until("overloaded reason", || {
        let seen = w.show();
        seen["seat"]["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("overloaded"))
            .then_some(seen)
    });
    assert!(!view["seat"]["enabled"].is_null());
    assert!(
        stand.posts(201).is_empty(),
        "overloaded host starts no window"
    );
}

#[test]
fn two_restart_limited_ready_tasks_are_named_in_flow_and_look() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    w.start();
    super::delivery::worker::register_starter(&w);
    let open = |key: &str, title: &str| -> String {
        w.apply(
            key,
            "commander",
            json!({"operation":"open","title":title,"body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
        )["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let a = open("limit-a", "Restart limit A");
    let b = open("limit-b", "Restart limit B");
    let source = w.show()["comments"][0]["source"].clone();
    seat_loop::bind_main(&w, source);
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE attempts(task TEXT PRIMARY KEY,report TEXT NOT NULL,trigger TEXT NOT NULL,last TEXT NOT NULL,count INTEGER NOT NULL) STRICT;")
        .unwrap();
    for id in [&a, &b] {
        db.execute(
            "INSERT INTO attempts(task,report,trigger,last,count) VALUES(?1,'','seat','3',2)",
            [id],
        )
        .unwrap();
    }
    seat_loop::enable(&w);
    let view = until("the seat tick to name both restart-limited tasks", || {
        let view = w.show();
        view["seat"]["reason"]
            .as_str()?
            .starts_with("restart limit reached")
            .then_some(view)
    });
    let reason = view["seat"]["reason"].as_str().unwrap();
    for id in [&a, &b] {
        assert!(
            reason.contains(&format!("restart limit reached · {id}")),
            "the check names both tasks: {reason}"
        );
    }
    let check = |task: &str, title: &str, delay: &str| {
        let view = w.show();
        let flow = &view["home"]["flow"];
        let matches = |line: &str| {
            line.contains(&format!(" · {title} · "))
                && line.contains(task)
                && line.contains(delay)
                && !line.contains("see auto check")
        };
        assert!(
            ["alerts", "tasks"]
                .iter()
                .flat_map(|k| flow[k].as_array().unwrap())
                .any(|line| matches(line.as_str().unwrap())),
            "{flow}"
        );
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "look"])
            .arg(&w.endpoint)
            .arg(w.credential("commander"))
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.lines().any(matches), "{text}");
    };
    check(&a, "Restart limit A", "restart limit reached · ");
    check(&b, "Restart limit B", "restart limit reached · ");
    let tx = db.unchecked_transaction().unwrap();
    tx.execute_batch("DELETE FROM attempts;").unwrap();
    for (id, deadline) in [(&a, 4102444800_i64), (&b, 4102444860)] {
        tx.execute(
            "INSERT OR REPLACE INTO seat_state VALUES('backoff:' || ?1,?2)",
            rusqlite::params![
                id,
                json!({"basis":"","deadline":deadline,"cause":"x".repeat(180)}).to_string()
            ],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    check(&a, "Restart limit A", "cooldown until 2100-01-01 00:00:00");
    check(&b, "Restart limit B", "cooldown until 2100-01-01 00:01:00");
    until("both cooldowns labeled in tick", || {
        let view = w.show();
        let reason = view["seat"]["reason"].as_str()?;
        (reason.contains(&a) && reason.contains(&b) && reason.contains("cooldown")).then_some(())
    });
    db.execute(
        "INSERT INTO retry_after VALUES(?1,'','seat',4102444920,1)",
        [&a],
    )
    .unwrap();
    check(&a, "Restart limit A", "backoff until 2100-01-01 00:02:00");
    db.execute("UPDATE retry_after SET report='older'", [])
        .unwrap();
    check(&a, "Restart limit A", "cooldown until 2100-01-01 00:00:00");
    assert!(!stand.requested_window(), "no window for blocked tasks");
    w.stop();
}
