use super::*;
use rusqlite::Connection;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Child, Stdio},
};

const BLOCKED: &str = "Worker w5 exit blocked";
const LIVE: &str = "Worker w5 live agent in slot";

struct Worker {
    w: Workspace,
    stand: Overlord,
    home: PathBuf,
    files: PathBuf,
    shell: Value,
    agent: Value,
    entered: Child,
}

impl Worker {
    fn registered() -> Self {
        let (w, stand, root) = fixture();
        let home = root.join("slots/1");
        let files = home.join("tree/.worker/.ac");
        let (project, bin) = (root.join("project"), root.join("bin"));
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&bin).unwrap();
        git(&project, &["init", "--quiet"]);
        git(
            &project,
            &["commit", "--quiet", "--allow-empty", "--message", "First"],
        );
        fs::write(bin.join("codex"), AGENT).unwrap();
        fs::set_permissions(bin.join("codex"), fs::Permissions::from_mode(0o755)).unwrap();
        w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
        register_starter(&w);
        let source = w.show()["comments"][0]["source"].clone();
        w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
        w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}));
        w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));

        let shell = pane(
            "%5",
            "shell",
            "thread-9",
            "running",
            json!({"session_id":null,"pid":77,"started":5,"cwd":home}),
        );
        stand.set(vec![shell.clone()]);
        let mut start = begin(&w, "w5", "codex", "%1")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        // Enter on the launch request while start is still watching for the agent.
        stand.post(200, 0);
        let entered = worker(&w, "%5", &["enter", "w5"]).spawn().unwrap();
        let pid = until("the agent mark", || {
            fs::read_to_string(files.join("agent"))
                .ok()?
                .parse::<u64>()
                .ok()
        });
        let agent = json!({"pid":pid,"started":6,"cwd":home,"task":{"finished_at":9}});
        let worker = Self {
            w,
            stand,
            home,
            files,
            shell,
            agent,
            entered,
        };
        worker.agent_state("working");
        assert!(start.wait().unwrap().success());
        assert_eq!(pass(&worker.w), "seen");
        assert!(worker.w.credential("w5").exists());
        worker
    }

    fn agent_state(&self, state: &str) {
        self.stand.set(vec![pane(
            "%5",
            "codex",
            "thread-9",
            state,
            self.agent.clone(),
        )]);
    }

    fn reported() -> Self {
        let worker = Self::registered();
        let w = &worker.w;
        w.apply(
            "take",
            "w5",
            json!({"operation":"take","task":TASK,"expected":w.basis()}),
        );
        w.apply("report","w5",json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":"ws-take","summary":"Done.","evidence":[{"reference":"fixture","observation":"Seen."}]}));
        worker.agent_state("idle");
        worker
    }

    #[track_caller]
    fn step(&self, act: &str) -> Value {
        let output = pass_command(&self.w).output().unwrap();
        let result: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|err| panic!("{err} {}", String::from_utf8_lossy(&output.stderr)));
        assert_eq!(
            result["act"],
            act,
            "{result} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            output.status.code(),
            Some(if act == "look" { 2 } else { 0 })
        );
        result
    }

    fn warning(&self, subject: &str) -> Option<Value> {
        let view = self.w.show();
        let mut rows = view["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["subject"] == subject);
        let row = rows.next()?;
        assert!(rows.next().is_none(), "duplicate {subject}");
        assert_eq!(row["session"], STARTER);
        assert_eq!(row["level"], "attention");
        assert!(
            view["grants"]
                .as_array()
                .unwrap()
                .iter()
                .any(|g| g["id"] == "w5-grant" && g["revoked_at"].is_null()),
            "worker was revoked while blocked"
        );
        Some(row.clone())
    }

    fn assert_no_exit(&self) {
        assert!(!self.files.join("exit").exists());
        assert!(self.files.exists() && self.w.credential("w5").exists());
        assert!(self.stand.posts(200).iter().all(|request| {
            request["key"] != "C-b"
                && request["text"] != "/exit"
                && !request["id"].as_str().is_some_and(|id| id.ends_with("-exit"))
        }));
    }

    fn exit(&self) {
        self.stand.answers(None);
        assert_eq!(self.step("exit")["standing"], "finished");
        assert!(self.files.join("exit").exists());
        assert!(!self.files.join("exit-refusals").exists());
        assert!(self.warning(BLOCKED).is_none());
    }

    fn close(&mut self) {
        fs::write(self.home.join("go"), "").unwrap();
        assert!(self.entered.wait().unwrap().success());
        self.stand.set(vec![self.shell.clone()]);
        self.step("close");
        self.stand.set(vec![]);
    }

    fn release(&self) {
        self.step("release");
        assert!(!self.files.exists());
        assert!(!self.w.credential("w5").exists());
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if matches!(self.entered.try_wait(), Ok(None)) {
            let _ = fs::write(self.home.join("go"), "");
            let _ = self.entered.wait();
        }
    }
}

#[test]
fn an_independent_take_keeps_the_reported_worker_alive() {
    let worker = Worker::reported();
    let w = &worker.w;
    w.apply("room", "commander", json!({"operation":"wip","limit":3,"reason":"Allow independent work"}));
    let other = w.apply("second", "commander", json!({"operation":"open","title":"Other","body":"Second task","requirements":"Finish it","consumer":"commander","session":"w5"}));
    let task = other["result"]["object"].as_str().unwrap();
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("independent", "commander", json!({"operation":"grant","session":"w5","scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["work"],"source":source,"reason":"Independent work"}));
    let take = w.apply("other-take","w5",json!({"operation":"take","task":task,"expected":w.basis_for(task)}));
    refused(pass_command(w), "running another task");
    worker.assert_no_exit();
    w.apply("other-report","w5",json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":take["result"]["key"],"summary":"Done.","evidence":[{"reference":"fixture","observation":"Seen."}]}));
    worker.exit();
}

#[test]
fn a_new_route_after_close_keeps_the_key_and_slot_until_its_return() {
    let mut worker = Worker::reported();
    let other = worker.w.apply("other","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Other","session":"w5"}));
    let id = &other["result"]["thread"];
    worker.exit();
    worker.close();
    let w = &worker.w;
    let route = |view: &Value| view["threads"].as_array().unwrap().iter().find(|t| t["id"] == *id).unwrap().clone();
    let seen = w.show_as(STARTER);
    let old = route(&seen);
    assert_eq!(old["session"], STARTER);
    w.apply("again",STARTER,json!({"operation":"assign","thread":id,"generation":old["generation"],"session":"w5","reason":"New assignment before release"}));
    worker_opencode_test::refuse_stale_pass(w, seen, "still owns a conversation");
    let current = w.show();
    assert_eq!(route(&current)["session"], "w5");
    assert!(current["grants"].as_array().unwrap().iter().any(|g| g["id"] == "w5-grant" && g["revoked_at"].is_null()));
    assert!(worker.files.exists() && w.credential("w5").exists());
    worker.release();
    assert_eq!(route(&w.show())["session"], STARTER);
}

#[test]
fn incomplete_running_ownership_cannot_authorize_exit() {
    let worker = Worker::registered();
    let w = &worker.w;
    w.apply("take", "w5", json!({"operation":"take","task":TASK,"expected":w.basis()}));
    worker.agent_state("idle");
    let current = w.show_as(STARTER);
    let mut bad = current.clone();
    bad["journal"]["tasks"][0].as_object_mut().unwrap().remove("sorties");
    let reason = "lacks worker supervision facts";
    worker_opencode_test::refuse_stale_pass(w, bad.clone(), reason);
    bad["journal"]["tasks"][0]["sorties"] = json!([]);
    worker_opencode_test::refuse_stale_pass(w, bad, reason);
    let mut moved = current;
    moved["journal"]["tasks"][0]["sorties"][0]["owner"] = json!("previous");
    worker_opencode_test::refuse_stale_pass(w, moved, "worker task changed before exit");
    worker.assert_no_exit();
}

fn writes(db: &Connection) -> i64 {
    db.query_row(
        "SELECT COUNT(*) FROM workspace_requests WHERE json_extract(request,'$.actor')=?1
         AND json_extract(request,'$.command.operation') IN ('observe','retract')",
        [STARTER],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn exit_warnings_restart_after_success_or_a_reason_change_and_clear_on_work() {
    let worker = Worker::reported();
    // A pre-upgrade holder has a token but no inventory identity yet.
    let state = worker.home.parent().unwrap().join("state.json");
    let mut slots: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
    assert!(slots.as_object_mut().unwrap().remove("inventory").is_some());
    fs::write(state, serde_json::to_vec(&slots).unwrap()).unwrap();
    let db = Connection::open(worker.w.store.join("journal.sqlite3")).unwrap();
    let mark = worker.files.join("exit");
    let unclear = "agent input is not clear";
    let check_input = "Input in pane %5 is not confirmed empty";
    let unknown = "agent state is unknown";
    let silent = || {
        worker.step("exit");
        assert!(!mark.exists());
        assert!(worker.warning(BLOCKED).is_none());
    };
    let blocked = |reason: &'static str, action: &str| {
        worker.stand.answers(Some((409, reason)));
        silent();
        silent();
        let before = writes(&db);
        worker.step("look");
        let row = worker.warning(BLOCKED).unwrap();
        assert!(row["summary"].as_str().unwrap().contains(action), "{row}");
        assert!(row["summary"].as_str().unwrap().contains(" claim:"));
        assert_eq!(writes(&db), before + 1, "one warning for {reason}");
        row
    };

    let first = blocked(unclear, check_input);
    let seen = first["observed_at"].as_str().unwrap();
    assert!(!seen.is_empty());
    let before = writes(&db);
    worker.step("look");
    assert_eq!(worker.warning(BLOCKED).unwrap()["observed_at"], seen);
    assert_eq!(writes(&db), before, "fresh warning rewritten");
    let aged = db.execute(
        "UPDATE workspace_readings SET observed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1900 seconds')
         WHERE source=?1 AND subject=?2",
        [STARTER, BLOCKED],
    ).unwrap();
    assert_eq!(aged, 1);
    worker.step("look");
    let renewed = worker.warning(BLOCKED).unwrap();
    assert!(renewed["observed_at"].as_str().unwrap() > seen);
    assert_eq!(writes(&db), before + 1, "one refresh after aging");
    // Replay the renewal so that membership stays true and only its version has expired.
    let renewal: String = db.query_row(
        "SELECT json_extract(request,'$.command') FROM workspace_requests WHERE sequence=?1",
        [renewed["report_sequence"].as_i64().unwrap()], |r| r.get(0),
    ).unwrap();
    refused(worker.w.command("stale", STARTER, serde_json::from_str(&renewal).unwrap()), "report changed");

    // Allow the same synthetic worker to try exiting again after a recorded success.
    worker.exit();
    fs::remove_file(&mark).unwrap();
    blocked(unclear, check_input);
    // exit_refusal_exact covers a later change back to an earlier reason.
    blocked(unknown, "Wait for overlord to report the state of pane %5");

    let warning = worker.warning(BLOCKED).unwrap();
    worker.agent_state("working");
    worker.step("wait");
    assert!(worker.warning(BLOCKED).is_none());
    assert!(!worker.files.join("exit-refusals").exists());
    // Recovery with no counter can only clear this inventory's exact marker.
    let summary = warning["summary"].as_str().unwrap();
    let (plain, marker) = summary.rsplit_once(" claim:").unwrap();
    let foreign = format!("{plain} claim:other:{}", marker.split_once(':').unwrap().1);
    for (key, text) in [("peer", foreign.as_str()), ("legacy", plain), ("renew", summary)] {
        worker.w.apply(key, STARTER, json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":BLOCKED,"level":"attention","summary":text}
        ]}));
        let prior = worker.warning(BLOCKED).unwrap();
        worker.step("wait");
        assert_eq!(worker.warning(BLOCKED), (text != summary).then_some(prior));
    }
    worker.agent_state("idle");
    worker.exit();
    fs::remove_file(&mark).unwrap();
    worker.stand.answers(Some((409, unknown)));
    silent();
    worker.exit();
}

#[test]
fn a_pane_whose_composer_cannot_be_read_is_closed_after_the_report_not_typed_into() {
    let mut worker = Worker::reported();
    worker.stand.draft("u");
    assert_eq!(worker.step("exit")["standing"], "finished");
    assert!(worker.files.join("exit").exists());
    assert!(!worker.files.join("exit-refusals").exists());
    assert!(worker.warning(BLOCKED).is_none());
    let posts = worker.stand.posts(200);
    assert!(posts.iter().all(|post| post["text"] != "/exit"), "no exit text: {posts:?}");
    let tail: Vec<_> = posts[posts.len() - 2..].iter().map(|post| (post["key"].as_str(), post["text"].as_str())).collect();
    assert_eq!(tail, [(Some("C-b"), None), (None, Some("x"))], "the pane is closed: {posts:?}");
    worker.close();
    worker.release();
}

#[test]
fn a_never_taken_rested_worker_closes_without_a_report() {
    let mut worker = Worker::registered();
    worker.agent_state("idle");
    worker.stand.draft("u");
    let mut bad = worker.w.show_as(STARTER);
    bad["journal"]["tasks"][0]["reports"] = json!([{"id":"fake","sortie":"missing","actor":"w5"}]);
    worker_opencode_test::refuse_stale_pass(&worker.w, bad, "worker task changed before exit");
    worker.step("exit");
    worker.assert_no_exit();
    worker.stand.draft("");
    worker.exit();
    worker.close();
    worker.release();
}

#[test]
fn a_live_agent_appearing_before_release_keeps_the_slot_and_one_warning() {
    let mut worker = Worker::reported();
    worker.exit();
    worker.close();

    // Only pass uses this listener, so the controller cannot consume the first observation.
    let stand = Overlord::start(&worker.w, vec![]);
    let foreign = json!({"pid":99,"started":7,"cwd":worker.home,"task":{"finished_at":9}});
    stand.then(vec![pane("%9", "codex", "other-session", "idle", foreign)]);
    let db = Connection::open(worker.w.store.join("journal.sqlite3")).unwrap();
    let before = writes(&db);
    for _ in 0..2 {
        worker.step("look");
        assert!(worker.files.join("worker.json").exists());
        assert!(worker.w.credential("w5").exists());
        let row = worker.warning(LIVE).unwrap();
        assert!(
            row["summary"].as_str().unwrap().contains("pane %9"),
            "{row}"
        );
        assert_eq!(writes(&db), before + 1, "live warning must be written once");
    }
    stand.set(vec![]);
    worker.release();
    assert!(worker.warning(LIVE).is_none());
}

#[test]
fn reused_slot_worker_record_survives_old_pass() {
    use super::worker_roots_test as roots;
    let mut old = Worker::reported();
    let root = old.w.directory.path();
    let slots = root.join("slots");
    let mark = roots::marker_for(&slots, &roots::token_at(&slots, "w5"));
    old.w.apply("rows", STARTER, json!({"operation":"observe","valid_seconds":3600,
        "readings":[{"subject":BLOCKED, "level":"attention","summary":format!("blocked{mark}")}]}));

    // Hold only this exit reply. Neither launch nor the replacement uses the delayed listener.
    let pane = pane("%5", "codex", "thread-9", "idle", old.agent.clone());
    let (listener, url, delay) = Overlord::unreachable(vec![pane]);
    delay.holds(true);
    Overlord::run(listener, delay.clone());
    let pass = pass_command(&old.w).env("AC_OVERLORD", url).stderr(Stdio::piped()).spawn().unwrap();
    delay.asked();
    assert!(roots::release_at(&slots, "w5").status.success());
    assert!(!old.home.join("tree/.worker").exists());
    roots::claim_at(&slots, root.join("project").to_str().unwrap(), "w6");
    fs::create_dir_all(&old.files).unwrap();
    let record = old.files.join("worker.json");
    let legacy = old.files.parent().unwrap().join("worker.json");
    let replacement = json!({"task":"none","agent":"codex","pane":"%9","pid":88,"started":6,"cwd":old.home});
    let bytes = replacement.to_string();
    fs::write(&record, &bytes).unwrap();
    fs::write(&legacy, &bytes).unwrap();
    // The replacement's refusal count shares the path the late success clears.
    let count = r#"{"reason":"x","count":3}"#;
    fs::write(old.files.join("exit-refusals"), count).unwrap();

    delay.holds(false);
    let late = pass.wait_with_output().unwrap();
    let error = String::from_utf8_lossy(&late.stderr);
    assert!(error.contains("no longer this token's claim"), "{error}");
    assert_eq!(delay.posts(200).len(), 1);
    fs::write(old.home.join("go"), "").unwrap();
    assert_eq!(old.entered.wait().unwrap().code(), Some(2));
    let _ = pass_command(&old.w).output().unwrap();
    assert_eq!(fs::read_to_string(record).unwrap(), bytes);
    assert_eq!(fs::read_to_string(legacy).unwrap(), bytes);
    assert!(!old.files.join("exit").exists());
    assert!(!old.files.join("status").exists());
    assert_eq!(fs::read_to_string(old.files.join("exit-refusals")).unwrap(), count);
    assert!(!roots::has(&old.w, STARTER, BLOCKED));
}
