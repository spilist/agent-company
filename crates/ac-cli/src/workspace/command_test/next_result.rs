use super::Workspace;
use serde_json::{Value, json};
use sha2::Digest;
use std::process::Command;

const A: &str = "ws-follow-task";

fn expected(w: &Workspace, task: &str) -> Value {
    let view = w.show();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == json!({"kind":"task","id":task}))
        .unwrap();
    thread["basis"]["task"]["expected"].clone()
}
fn take(w: &Workspace, key: &str, actor: &str, task: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"take","task":task,"expected":expected(w, task)}),
    )
}
fn report(w: &Workspace, key: &str, actor: &str, task: &str, sortie: &str) -> Value {
    w.apply(
        key,
        actor,
        json!({"operation":"report","task":task,"expected":expected(w, task),
            "sortie":sortie,"summary":"The condition was handled.",
            "evidence":[{"reference":"fixture","observation":"The work was delivered."}]}),
    )
}
fn accept(w: &Workspace, key: &str, actor: &str, task: &str, counterexample: &str) -> Value {
    let view = w.show();
    let row = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == task)
        .unwrap();
    let report = row["latest_report"].as_str().unwrap();
    w.apply(
        key,
        actor,
        json!({"operation":"assess","task":task,"expected":expected(w, task),
            "report":report,"verdict":"accept","summary":"The result is checked.",
            "evidence":[{"reference":"fixture","observation":format!("Counterexample: {counterexample}\nRuled out by the fixture path.")}]}),
    )
}
fn grant(w: &Workspace, key: &str, actor: &str, scope: Value, capability: &str) {
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        key,
        "commander",
        json!({"operation":"grant","session":actor,"scope":scope,"capabilities":[capability],
            "source":source,"reason":"Fixture bounded authority"}),
    );
}
fn register(w: &Workspace, actor: &str) {
    w.apply(
        &format!("register-{actor}"),
        "commander",
        json!({"operation":"register","session":actor,"engine":"claude","provider_session":format!("fixture-{actor}"),"label":actor}),
    );
    let keyed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "key", w.store.to_str().unwrap(), actor])
        .output()
        .unwrap();
    assert!(keyed.status.success());
}
#[test]
fn an_existing_follow_up_condition_is_next_and_only_a_fresh_grant_takes_it() {
    let w = Workspace::new();
    let requirements_a =
        "1. Counterexample: the first condition is hidden.\nRuled out by the first result.";
    w.apply(
        "follow",
        "commander",
        json!({"operation":"open","title":"Follow up","body":"Handle the first condition",
            "requirements":requirements_a,"consumer":"commander","session":"worker-a"}),
    );
    grant(
        &w,
        "grant-a-work",
        "worker-a",
        json!({"kind":"target","key":format!("task:{A}")}),
        "work",
    );
    let taken_a = take(&w, "take-a", "worker-a", A);
    let sortie_a = taken_a["result"]["key"].as_str().unwrap().to_owned();
    report(&w, "report-a", "worker-a", A, &sortie_a);
    accept(
        &w,
        "accept-a",
        "commander",
        A,
        "the first condition is hidden.",
    );
    let before_a = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == A)
        .unwrap()
        .clone();
    let before_grant = w.show()["grants"].clone();
    let requirements_b =
        "1. Counterexample: the follow-up task is hidden.\nRuled out by the next condition.";
    let thread_a = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["target"] == json!({"kind":"task","id":A}))
        .unwrap()
        .clone();
    let mission = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == A)
        .unwrap()["mission"]
        .as_str()
        .unwrap()
        .to_owned();
    let followed = w.apply(
        "follow-b",
        "commander",
        json!({"operation":"work","thread":A,"basis":thread_a["basis"],"mission":mission,
            "mission_revision":1,"title":"Second condition","requirements":requirements_b,
            "consumer":"worker-b","session":null}),
    );
    let b = followed["result"]["object"].as_str().unwrap().to_owned();
    let shown = w.show();
    assert_eq!(shown["next"]["action"], "take", "{}", shown["next"]);
    assert_eq!(shown["next"]["task"], b, "{}", shown["next"]);
    assert_eq!(
        shown["next"]["condition"],
        "Counterexample: the follow-up task is hidden. Ruled out by the next condition.",
        "{}",
        shown["next"]
    );

    let old = w
        .command(
            "old-take-b",
            "worker-a",
            json!({"operation":"take","task":b,"expected":expected(&w, &b)}),
        )
        .output()
        .unwrap();
    assert_eq!(old.status.code(), Some(2), "old authority must not take B");
    register(&w, "worker-c");
    register(&w, "worker-d");
    grant(
        &w,
        "grant-c-work",
        "worker-c",
        json!({"kind":"target","key":format!("task:{b}")}),
        "work",
    );
    grant(
        &w,
        "grant-d-work",
        "worker-d",
        json!({"kind":"target","key":format!("task:{b}")}),
        "work",
    );
    let mut command_c = w.command(
        "take-c",
        "worker-c",
        json!({"operation":"take","task":b,"expected":expected(&w, &b)}),
    );
    let mut command_d = w.command(
        "take-d",
        "worker-d",
        json!({"operation":"take","task":b,"expected":expected(&w, &b)}),
    );
    let (c, d) = std::thread::scope(|scope| {
        let c = scope.spawn(move || command_c.output().unwrap());
        let d = scope.spawn(move || command_d.output().unwrap());
        (c.join().unwrap(), d.join().unwrap())
    });
    assert_ne!(
        c.status.success(),
        d.status.success(),
        "exactly one take wins"
    );
    let (winner, winner_key, receipt) = if c.status.success() {
        ("worker-c", "take-c", c)
    } else {
        ("worker-d", "take-d", d)
    };
    let taken: Value = serde_json::from_slice(&receipt.stdout).unwrap();
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    let row_b = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == b)
        .unwrap()
        .clone();
    assert_eq!(
        row_b["sorties"].as_array().unwrap().len(),
        1,
        "one sortie only"
    );
    assert_eq!(row_b["sorties"][0]["owner"], winner);
    assert_eq!(row_b["sorties"][0]["id"], sortie);
    assert_eq!(row_b["state"]["phase"], "running");
    let _ = winner_key;
    report(&w, "report-b", winner, &b, &sortie);
    grant(
        &w,
        "grant-b-assess",
        "worker-b",
        json!({"kind":"target","key":format!("task:{b}")}),
        "assess",
    );
    let shown = w.show();
    assert_eq!(shown["next"]["action"], "assess", "{}", shown["next"]);
    assert_eq!(shown["next"]["actor"], "worker-b", "{}", shown["next"]);
    accept(
        &w,
        "accept-b",
        "worker-b",
        &b,
        "the follow-up task is hidden.",
    );
    let after = w.show();
    let after_a = after["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == A)
        .unwrap()
        .clone();
    assert_eq!(
        before_a, after_a,
        "past A report and assessment stay byte-identical"
    );
    for grant in before_grant.as_array().unwrap() {
        assert!(
            after["grants"].as_array().unwrap().contains(grant),
            "old grant preserved"
        );
    }
    assert!(
        after["next"]["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("achieved:")),
        "{}",
        after["next"]
    );
}

#[test]
fn a_reported_condition_names_its_independent_consumer_to_assess() {
    let w = Workspace::new();
    let requirements = "1. Counterexample: the report is judged by its author.\nRuled out by an independent consumer.";
    w.apply(
        "report-task",
        "commander",
        json!({"operation":"open","title":"Independent judge","body":"Deliver and assess",
            "requirements":requirements,"consumer":"worker-b","session":"worker-a"}),
    );
    let task = "ws-report-task-task";
    grant(
        &w,
        "grant-work",
        "worker-a",
        json!({"kind":"target","key":format!("task:{task}")}),
        "work",
    );
    grant(
        &w,
        "grant-assess",
        "worker-b",
        json!({"kind":"target","key":format!("task:{task}")}),
        "assess",
    );
    let taken = take(&w, "take", "worker-a", task);
    let sortie = taken["result"]["key"].as_str().unwrap().to_owned();
    report(&w, "report", "worker-a", task, &sortie);
    let before_report = w.show()["journal"]["tasks"][0]["reports"].clone();
    let next = w.show()["next"].clone();
    assert_eq!(next["action"], "assess", "{next}");
    assert_eq!(next["task"], task, "{next}");
    assert_eq!(next["actor"], "worker-b", "{next}");
    assert_eq!(
        next["condition"],
        "Counterexample: the report is judged by its author. Ruled out by an independent consumer.",
        "{next}"
    );
    accept(
        &w,
        "accept",
        "worker-b",
        task,
        "the report is judged by its author.",
    );
    let after = w.show();
    assert_eq!(after["journal"]["tasks"][0]["reports"], before_report);
    assert!(
        after["next"]["reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("achieved:")),
        "{}",
        after["next"]
    );
}

/// One `ac worker cron` wake against the fixture's server with a fake `codex` that records the
/// line it was started with and exits.
#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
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
    std::fs::write(
        &fake,
        format!(
            concat!(
                "#!",
                "/bin/sh\n",
                "for line; do :; done\nprintf '%s\\n' \"$line\" >> {}\n"
            ),
            root.join("prompts").display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn a_wake_with_nothing_to_take_opens_one_uncovered_goal_condition_and_a_member_takes_it() {
    let w = Workspace::new();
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
    let source = shown["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == thread)
        .unwrap()["source"]
        .clone();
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
    // Main opens work for the first condition only; it is finished and accepted.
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
    assert_eq!(shown["next"]["action"], "create", "{}", shown["next"]);
    let digest: String = sha2::Sha256::digest(format!("{mission}:1:{condition}").as_bytes())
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

    // A member credential with only `work` is not shown the condition and opens nothing, while
    // main's board still shows it.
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

    // With `create` the wake opens it once and hands it to the member it starts.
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

    // A later wake with the task still ready opens nothing more.
    let again = wake(&w, wakes.path(), "cron-host");
    assert!(again["opened"].is_null(), "{again}");
    let basis = w.show()["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["basis"]
        .clone();
    // A second observer holding `create` sends the same key from its own later board.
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
    // A reader whose board predates that opening, under another key, is refused at commit.
    let stale = w
        .command(
            "next-stale-reader",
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

    // The member woken for it takes it with its standing grant; the consumer accepts.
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
            .is_some_and(|r| r.starts_with("achieved:")),
        "{}",
        after["next"]
    );
}
