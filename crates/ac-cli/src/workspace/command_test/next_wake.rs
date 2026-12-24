#![cfg(target_os = "linux")]
use super::Workspace;
use super::{accept, grant, register, report, take};
use serde_json::{Value, json};
use sha2::Digest;
use std::process::Command;

fn wake(w: &Workspace, root: &std::path::Path, actor: &str) -> Value {
    let path = format!(
        "{}:{}",
        root.join("bin").display(),
        std::env::var("PATH").unwrap()
    );
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(root.join("state"))
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .arg(root.join("repo"))
        .arg("codex")
        .env("PATH", path)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_WORKER_LOADAVG_FILE", "/nonexistent")
        .env("HOME", "/nonexistent")
        .env("AC_SLOT_COUNT", "2")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn wake_fixture(root: &std::path::Path) {
    let (repo, bin) = (root.join("repo"), root.join("bin"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=fixture",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ][..],
    ] {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let fake = bin.join("codex");
    crate::fixture::executable::script(
        &fake,
        format!(
            concat!(
                "#!",
                "/bin/sh\n",
                "for line; do :; done\nprintf '%s\\n' \"$line\" >> {}\n"
            ),
            root.join("prompts").display()
        ),
    );
}

fn select(w: &Workspace, actor: &str) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "select", &w.endpoint])
        .arg(w.credential(actor))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn a_wake_with_nothing_to_take_opens_one_uncovered_goal_condition_and_a_member_takes_it() {
    let w = Workspace::new();
    crate::seat_loop::enable(&w);
    let wakes = tempfile::tempdir().unwrap();
    wake_fixture(wakes.path());
    let thread = w.apply(
        "condition-discussion",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Remaining goal condition","session":"worker-a"}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let shown = w.show();
    let said = shown["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == thread)
        .unwrap()
        .clone();
    let source = said["source"].clone();
    let basis = shown["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    let basis_of = |w: &Workspace| {
        w.show()["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == thread)
            .unwrap()["basis"]
            .clone()
    };
    let first =
        "Counterexample: the first goal condition is missing. Ruled out by the first result.";
    let intent = "1. Counterexample: the first goal condition is missing.\nRuled out by the first result.\n2. Counterexample: an open goal condition has no task.\nRuled out by opening the next condition.";
    let mission = w.apply(
        "open-revision-goal",
        "commander",
        json!({"operation":"interpret","thread":thread,"basis":basis,"mission":null,
            "mission_revision":null,"title":"Open revision goal","intent":intent,
            "source":source,"reason":"Preserve the goal condition","repository":null}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        w.show()["uncovered"].is_null(),
        "a goal without work is main's to plan"
    );
    let planned = w.apply(
        "plan-first",
        "commander",
        json!({"operation":"work","thread":thread,"basis":basis_of(&w),"mission":mission,
            "mission_revision":1,"title":"First result","requirements":format!("1. {first}"),
            "consumer":"commander","session":null,"repository":null}),
    )["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    grant(
        &w,
        "grant-a-company",
        "worker-a",
        json!({"kind":"company"}),
        "work",
    );
    let taken = take(&w, "take-first", "worker-a", &planned);
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    assert!(
        w.show()["uncovered"].is_null(),
        "work still open: main plans"
    );
    report(&w, "report-first", "worker-a", &planned, &sortie);
    accept(
        &w,
        "accept-first",
        "commander",
        &planned,
        "the first goal condition is missing. Ruled out by the first result.",
    );
    let condition = "Counterexample: an open goal condition has no task. Ruled out by opening the next condition.";
    let shown = w.show();
    assert_eq!(
        shown["uncovered"]["mission"], mission,
        "{}",
        shown["uncovered"]
    );
    assert_eq!(shown["uncovered"]["condition"], condition);
    assert_eq!(shown["uncovered"]["revision"], 1);
    assert_eq!(shown["uncovered"]["thread"], thread);
    let text = super::look(&w);
    assert!(
        text.contains(&format!("uncovered {mission} revision 1 ")),
        "{text}"
    );
    assert_eq!(shown["next"]["action"], "create", "{}", shown["next"]);
    let digest: String = sha2::Sha256::digest(format!("{mission}:1:1:{condition}").as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(shown["uncovered"]["key"], format!("next-{}", &digest[..48]));
    let tasks_of = |w: &Workspace| -> Vec<Value> {
        w.show()["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["mission"] == mission && t["id"] != planned)
            .cloned()
            .collect()
    };

    register(&w, "cron-host");
    grant(
        &w,
        "grant-cron-work",
        "cron-host",
        json!({"kind":"company"}),
        "work",
    );
    assert!(w.show_as("cron-host")["uncovered"].is_null());
    let idle = wake(&w, wakes.path(), "cron-host");
    assert_eq!(idle["act"], "idle", "{idle}");
    assert!(idle["opened"].is_null(), "{idle}");
    assert!(tasks_of(&w).is_empty());
    assert_eq!(w.show()["uncovered"]["mission"], mission);

    grant(
        &w,
        "grant-cron-create",
        "cron-host",
        json!({"kind":"company"}),
        "create",
    );
    let ran = wake(&w, wakes.path(), "cron-host");
    assert_eq!(ran["act"], "ran", "{ran}");
    assert_eq!(ran["released"], true, "{ran}");
    let created = tasks_of(&w);
    assert_eq!(created.len(), 1, "{created:?}");
    let task = created[0]["id"].as_str().unwrap().to_owned();
    assert_eq!(ran["opened"]["task"], task, "{ran}");
    assert_eq!(created[0]["state"]["phase"], "ready");
    assert_eq!(
        created[0]["revisions"][0]["requirements"],
        format!("1. {condition}")
    );
    let prompts = std::fs::read_to_string(wakes.path().join("prompts")).unwrap();
    assert!(prompts.contains(&task), "{prompts}");
    assert!(w.show()["uncovered"].is_null(), "{}", w.show()["uncovered"]);

    let again = wake(&w, wakes.path(), "cron-host");
    assert!(again["opened"].is_null(), "{again}");
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    let second = w
        .command(
            shown["uncovered"]["key"].as_str().unwrap(),
            "commander",
            json!({"operation":"work","thread":thread,"basis":basis,"mission":mission,
            "mission_revision":1,"title":condition,"requirements":format!("1. {condition}"),
            "consumer":"commander","session":null,"repository":null}),
        )
        .output()
        .unwrap();
    assert!(
        !second.status.success(),
        "the fixed key refuses a second opening"
    );
    let stale = w
        .command(
            &format!("next-{}", "a".repeat(48)),
            "cron-host",
            json!({"operation":"work","thread":thread,"basis":basis_of(&w),"mission":mission,
            "mission_revision":1,"title":condition,"requirements":format!("1. {condition}"),
            "consumer":"commander","session":null,"repository":null}),
        )
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&stale.stderr).contains("already covered"),
        "{}",
        String::from_utf8_lossy(&stale.stderr)
    );
    assert_eq!(
        tasks_of(&w).len(),
        1,
        "the same condition opens one task only"
    );

    let competing = w
        .command(
            &format!("next-{}", "b".repeat(48)),
            "cron-host",
            json!({"operation":"work","thread":thread,"basis":basis_of(&w),"mission":mission,
            "mission_revision":1,"title":"Another result","requirements":"1. Another result",
            "consumer":"commander","session":null,"repository":null}),
        )
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&competing.stderr).contains("unfinished work"));
    let taken = take(&w, "take-cron", "cron-host", &task);
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    report(&w, "report-cron", "cron-host", &task, &sortie);
    accept(
        &w,
        "accept-cron",
        "commander",
        &task,
        "an open goal condition has no task. Ruled out by opening the next condition.",
    );
    let after = w.show();
    assert!(after["uncovered"].is_null(), "{}", after["uncovered"]);
    assert!(
        after["next"]["reason"]
            .as_str()
            .is_some_and(|r| r == format!("awaiting_outcome:{mission}")),
        "{}",
        after["next"]
    );
    let goal = after["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["mission"] == mission.as_str())
        .unwrap();
    w.apply(
        "conclude",
        "commander",
        json!({"operation":"conclude_goal","mission":mission,"mission_revision":1,
            "work_key":goal["work_key"],"outcome":"achieved","reason":"Both conditions hold.",
            "evidence":[{"reference":"fixture","observation":"Read both results."}]}),
    );
    assert!(
        w.show()["next"]["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("achieved:")),
        "{}",
        w.show()["next"]
    );
    let concluded = w
        .command(
            &format!("next-{}", "c".repeat(48)),
            "cron-host",
            json!({"operation":"work","thread":thread,"basis":basis_of(&w),"mission":mission,
            "mission_revision":1,"title":"Another result","requirements":"1. Another result",
            "consumer":"commander","session":null,"repository":null}),
        )
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&concluded.stderr).contains("recorded outcome"),
        "a wake planned before the conclusion must not reopen the goal: {concluded:?}"
    );
    w.apply(
        "revise-away",
        "commander",
        json!({"operation":"revise","task":task,"expected":super::expected(&w,&task),
        "title":"Another result","requirements":"1. Check a different result",
        "consumer":"commander","reason":"Change the planned outcome"}),
    );
    let taken = take(&w, "take-other", "cron-host", &task);
    report(
        &w,
        "report-other",
        "cron-host",
        &task,
        taken["result"]["key"].as_str().unwrap(),
    );
    accept(
        &w,
        "accept-other",
        "commander",
        &task,
        "the other result is missing.",
    );
    let reopened = w.show()["uncovered"].clone();
    assert_eq!(reopened["condition"], condition);
    assert_ne!(reopened["key"], shown["uncovered"]["key"]);
    let command = |actor| {
        w.command(
            reopened["key"].as_str().unwrap(),
            actor,
            json!({"operation":"work","thread":thread,"basis":reopened["basis"],"mission":mission,
        "mission_revision":1,"title":condition,"requirements":format!("1. {condition}"),
        "consumer":"commander","session":null,"repository":null}),
        )
    };
    let mut left = command("commander");
    let mut right = command("cron-host");
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(move || left.output().unwrap());
        let b = right.output().unwrap();
        (a.join().unwrap(), b)
    });
    assert_ne!(a.status.success(), b.status.success(), "{a:?} {b:?}");
    let tasks = tasks_of(&w);
    assert_eq!(tasks.len(), 2);
    let new = tasks.iter().find(|t| t["id"] != task).unwrap();
    take(
        &w,
        "take-reopened",
        "cron-host",
        new["id"].as_str().unwrap(),
    );
    let sortie = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == new["id"])
        .unwrap()["current_sortie"]
        .as_str()
        .unwrap()
        .to_owned();
    let new = new["id"].as_str().unwrap();
    report(&w, "report-reopened", "cron-host", new, &sortie);
    accept(
        &w,
        "accept-reopened",
        "commander",
        new,
        "an open goal condition has no task. Ruled out by opening the next condition.",
    );
    w.apply(
        "revise-reopened-away",
        "commander",
        json!({"operation":"revise","task":new,"expected":super::expected(&w,new),
        "title":"Another result","requirements":"1. Check a third result",
        "consumer":"commander","reason":"Change the planned outcome"}),
    );
    let taken = take(&w, "take-third", "cron-host", new);
    let sortie = taken["result"]["key"].as_str().unwrap();
    report(&w, "report-third", "cron-host", new, sortie);
    accept(
        &w,
        "accept-third",
        "commander",
        new,
        "the other result is missing.",
    );
    let wake_read = select(&w, "cron-host");
    assert_eq!(wake_read["uncovered"]["condition"], condition);
    assert_eq!(wake_read["uncovered"], w.show_as("cron-host")["uncovered"]);
    w.apply(
        "amend-goal-source",
        "commander",
        json!({"operation":"amend","thread":thread,"comment":said["id"],"body":"A changed goal"}),
    );
    assert!(w.show_as("cron-host")["uncovered"].is_null());
    let amended = select(&w, "cron-host");
    assert!(
        amended["uncovered"].is_null(),
        "a wake must not open work from a goal its source changed: {amended}"
    );
}
