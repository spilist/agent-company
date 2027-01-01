use super::*;

fn project(root: &Path, message: &str) -> PathBuf {
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", message],
    );
    project
}

fn join(w: &Workspace, name: &str) {
    w.apply(name, "commander", json!({"operation":"register","session":name,"engine":"codex","provider_session":name,"label":name}));
    w.issue_key(name);
}

fn prepare(w: &Workspace, root: &Path, project: &Path, title: &str) -> Value {
    crate::seat_loop::account(root, project);
    w.apply("request", "commander", json!({"operation":"open","title":title,"body":"Continue work","requirements":"Finished","consumer":"commander","session":null}));
    for name in ["z-main", "old-worker"] {
        join(w, name);
    }
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":["z-main"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("main-binding", "z-main", json!({"operation":"bind","commission":"main-commission","generation":0,"session":"z-main","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Main registered"}]}));
    w.apply("old-grant", "commander", json!({"operation":"grant","session":"old-worker","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture"}));
    let view = w.show();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    w.apply("old-assign", "z-main", json!({"operation":"assign","thread":TASK,"generation":thread["generation"],"expected":w.basis(),"session":"old-worker","reason":"Fixture"}));
    w.apply(
        "old-take",
        "old-worker",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    )
}

fn head(root: &Path) -> String {
    let mut git = Command::new("git");
    let output = git.arg("-C").arg(root).args(["rev-parse", "HEAD"]).output();
    String::from_utf8(output.unwrap().stdout).unwrap().trim().to_owned()
}

fn phase(w: &Workspace) -> Value {
    w.show()["journal"]["tasks"][0]["state"]["phase"].clone()
}

fn resume_ticks(w: &mut Workspace) {
    w.restart_with("resume-enabled", "");
}

fn slot(root: &Path, args: &[&str]) -> Value {
    let mut ac = Command::new(env!("CARGO_BIN_EXE_ac"));
    ac.arg("slot").args(args).env("AC_SLOTS", root.join("slots")).env("AC_SLOT_COUNT", "5");
    let output = ac.output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn saved_draft(root: &Path) -> String {
    let project = root.join("project");
    git(root, &["init", "--quiet", "--bare", "origin.git"]);
    git(&project, &["remote", "add", "origin", root.join("origin.git").to_str().unwrap()]);
    std::fs::write(project.join(".gitignore"), "seen*\ngo\n").unwrap();
    git(&project, &["add", ".gitignore"]);
    git(&project, &["commit", "--quiet", "-m", "Ignore the fake member's files"]);
    git(&project, &["checkout", "--quiet", "-b", "worker/old-worker@ws-request-task"]);
    std::fs::write(project.join("draft"), "half done").unwrap();
    git(&project, &["add", "draft"]);
    git(&project, &["commit", "--quiet", "-m", "Saved"]);
    let saved = head(&project);
    git(&project, &["checkout", "--quiet", "-"]);
    git(&project, &["commit", "--quiet", "--allow-empty", "-m", "Newer main"]);
    git(&project, &["push", "--quiet", &format!("file://{}/origin.git", root.display()), "HEAD"]);
    saved
}

fn answer(w: &Workspace, key: &str, body: &str) {
    w.apply(key, "z-main", json!({"operation":"comment","thread":TASK,"body":body}));
}

fn settle() {
    std::thread::sleep(std::time::Duration::from_secs(3));
}

struct Machine {
    name: &'static str,
    root: PathBuf,
}

impl Machine {
    fn new(w: &Workspace, root: &Path, name: &'static str) -> Self {
        join(w, name);
        w.apply(&format!("{name}-work"), "commander", json!({"operation":"grant","session":name,"scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member"}));
        let machine = root.join(name);
        std::fs::create_dir(&machine).unwrap();
        git(&machine, &["clone", "--quiet", root.join("origin.git").to_str().unwrap(), "project"]);
        Self {
            name,
            root: machine,
        }
    }

    fn wake(&self, w: &Workspace, stand: &Overlord, root: &Path) -> std::process::Child {
        std::fs::create_dir_all(root.join("bin")).unwrap();
        crate::fixture::executable::script(root.join("bin/codex"), super::AGENT);
        w.wake_command(
            stand,
            &w.endpoint,
            &self.root.join("state"),
            self.name,
            &self.root.join("project"),
            "codex",
            &root.join("bin"),
        )
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap()
    }

    fn member(&self, w: &Workspace) -> (PathBuf, Value) {
        let tree = self.root.join("slots/1/tree");
        until("the member's prompt", || tree.join("seen").exists().then_some(()));
        assert!(std::fs::read_to_string(tree.join("seen")).unwrap().contains(TASK));
        let mut ac = Command::new(env!("CARGO_BIN_EXE_ac"));
        ac.args(["workspace", "task", &w.endpoint]).arg(w.credential(self.name)).arg(TASK);
        let read = serde_json::from_slice(&ac.output().unwrap().stdout).unwrap();
        (tree, read)
    }

    fn report(&self, w: &Workspace, commit: &str) -> String {
        let _ = std::fs::remove_file(w.store.join("report-commit-fixture"));
        let branch = format!("{commit}:refs/heads/worker/{}@{TASK}", self.name);
        git(&self.root.join("slots/1/tree"), &["push", "--quiet", "origin", &branch]);
        let sortie = w.show()["journal"]["tasks"][0]["current_sortie"].clone();
        let report = |summary: &str| json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":summary,"evidence":[{"reference":"fixture","observation":"Done"}],"commit":commit});
        w.reject(&format!("{}-blank", self.name), self.name, report(" "));
        w.apply(&format!("{}-report", self.name), self.name, report("Delivered"));
        let task = w.show()["journal"]["tasks"][0].clone();
        assert_eq!(task["continues"], commit, "{task}");
        task["reports"][1]["summary"].as_str().unwrap().to_owned()
    }
}

fn hex(text: &str, bytes: usize) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(text.as_bytes());
    hash.iter().take(bytes).map(|b| format!("{b:02x}")).collect()
}

fn broken_worker(root: &Path) {
    let hex = hex("unrelated", 8);
    let project = root.join("project");
    slot(root, &["claim", project.to_str().unwrap(), &format!("ar-{hex}-1")]);
    let files = root.join("slots/1/tree/.worker/.ac");
    std::fs::create_dir_all(&files).unwrap();
    let record = json!({"task":"unrelated","agent":"codex"});
    std::fs::write(files.join("worker.json"), record.to_string()).unwrap();
    std::fs::write(root.join("slots/1/tree/.git"), "broken").unwrap();
}

fn answered(wake: std::process::Child) -> Value {
    let output = wake.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn unobservable(w: &Workspace, machine: &Machine, wake: std::process::Child, saved: &str, expected: &str) {
    let reply = answered(wake);
    assert_eq!(reply["act"], "unobservable", "{reply}");
    assert!(reply["reason"].as_str().unwrap().contains("Linux /proc"), "{reply}");
    assert!(!machine.root.join("slots/1/tree/seen").exists());
    let task = &w.show()["journal"]["tasks"][0];
    assert_eq!(task["state"]["phase"], expected);
    assert_eq!(task["continues"], saved);
}

#[test]
fn one_scheduled_member_continues_the_saved_commit_of_an_answered_wait_another_session_left() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "First");
    let picked = prepare(&w, &root, &project, "Resume");
    let saved = saved_draft(&root);
    git(&project, &["push", "--quiet", "origin", "worker/old-worker@ws-request-task"]);
    broken_worker(&root);
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":saved}));
    w.apply("ended", "commander", json!({"operation":"revoke","grant":"old-grant","reason":"The session ended"}));
    resume_ticks(&mut w);
    crate::seat_loop::enable(&w);
    let machines = ["cron-a", "cron-b"].map(|name| Machine::new(&w, &root, name));
    settle();
    assert_eq!(phase(&w), "waiting", "nobody answered");
    assert_eq!(answered(machines[0].wake(&w, &stand, &root))["act"], "idle");
    let claim = slot(&root, &["claim", project.to_str().unwrap(), "old-worker"]);
    answer(&w, "resume-answer", "Use the blue one");
    settle();
    assert_eq!(phase(&w), "waiting", "a live worker holds the task");
    slot(&root, &["release", claim["token"].as_str().unwrap()]);
    until("the answered wait to become ready", || (phase(&w) == "ready").then_some(()));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let origins: (i64, i64) = db.query_row("SELECT sum(key GLOB 'return-*' AND json_extract(receipt,'$.origin')='patrol'), sum(key='resume-answer' AND json_extract(receipt,'$.origin') IS NOT NULL) FROM workspace_requests", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(origins, (1, 0));

    let wakes = machines.each_ref().map(|machine| machine.wake(&w, &stand, &root));
    if !cfg!(target_os = "linux") {
        for (machine, wake) in machines.iter().zip(wakes) {
            unobservable(&w, machine, wake, &saved, "ready");
        }
        return;
    }
    let winner = until("one member", || {
        (0..machines.len()).find(|index| {
            machines[*index]
                .root
                .join("slots/1/tree/seen")
                .exists()
        })
    });
    let machine = &machines[winner];
    let member = machine.member(&w);
    assert!(member.1.to_string().contains("Use the blue one"));
    assert_eq!(member.1["journal"]["tasks"][0]["continues"], *saved);
    let overlapping = answered(machine.wake(&w, &stand, &root));
    assert_ne!(overlapping["act"], "ran", "{overlapping}");
    let tree = &member.0;
    git(tree, &["fetch", "--quiet"]);
    git(tree, &["checkout", "--quiet", "--detach", &saved]);
    assert_eq!(std::fs::read_to_string(tree.join("draft")).unwrap(), "half done");
    git(tree, &["commit", "--quiet", "--allow-empty", "-m", "Finished"]);
    let generation = w.basis()["generation"].clone();
    assert_eq!((phase(&w), generation), (json!("running"), json!(2)));
    assert_eq!(machine.report(&w, &head(tree)), "Delivered");
    for (index, wake) in wakes.into_iter().enumerate() {
        let tree = machines[index].root.join("slots/1/tree");
        let _ = std::fs::write(tree.join("go"), "");
        let result = answered(wake);
        if index == winner {
            assert_eq!(result["act"], "ran", "{result}");
        } else {
            assert!(matches!(result["act"].as_str(), Some("take_failed" | "idle")), "{result}");
            assert!(!tree.join("seen").exists());
        }
    }
    let view = w.show();
    let sorties = view["journal"]["tasks"][0]["sorties"].as_array().unwrap();
    assert_eq!(sorties.len(), 2);
    assert_eq!(sorties[1]["owner"], machines[winner].name);
    assert!(stand.posts(201).is_empty(), "no window opens");
}

fn request_repair(w: &Workspace) {
    w.apply(
        &format!("repair-{}", hex(&format!("{TASK}:ws-old-report"), 16)),
        STARTER,
        json!({"operation":"comment","thread":TASK,"body":"Repair the reported commit"}),
    );
}

#[test]
fn a_repair_waits_for_the_reporting_worker_to_leave_and_continues_its_commit() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "Reported work");
    let picked = prepare(&w, &root, &project, "Repair");
    let commit = saved_draft(&root);
    git(&project, &["push", "--quiet", "origin", "worker/old-worker@ws-request-task"]);
    w.apply("old-report", "old-worker", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Reported","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit}));
    slot(&root, &["claim", project.to_str().unwrap(), "old-worker"]);
    let cwd = root.join("slots/1");
    let files = cwd.join("tree/.worker/.ac");
    std::fs::create_dir_all(&files).unwrap();
    let pid = i32::MAX;
    std::fs::write(files.join("worker.json"), json!({"task":TASK,"agent":"codex","pane":"%4","pid":pid,"started":5,"cwd":cwd,"seat_start":false}).to_string()).unwrap();
    let live = |delivery: &str| pane("%4", "codex", "old-worker", "working", json!({"pid":pid,"started":5,"cwd":cwd,"delivery":delivery}));
    request_repair(&w);
    resume_ticks(&mut w);
    crate::seat_loop::enable(&w);
    for delivery in ["none", "unknown"] {
        stand.set(vec![live(delivery)]);
        settle();
        let view = w.show();
        let task = &view["journal"]["tasks"][0];
        assert_eq!(task["state"]["phase"], "reported", "{delivery}");
        assert_eq!(task["sorties"][0]["owner"], "old-worker");
        let sessions = view["sessions"].as_array().unwrap();
        let old = sessions.iter().find(|s| s["id"] == "old-worker").unwrap();
        assert_eq!(old["engine"], "codex", "{delivery}");
        assert_eq!(slot(&root, &["list"])["slots"][0]["owner"], "old-worker");
        assert!(grant_live(&w, "old-grant"));
    }
    stand.set(vec![]);
    std::fs::write(files.join("status"), "0").unwrap();
    until("the repair to become ready", || (phase(&w) == "ready").then_some(()));
    assert!(slot(&root, &["list"])["slots"][0]["owner"].is_null());
    assert_eq!(w.show()["threads"][0]["route_role"], "main");
    let machine = Machine::new(&w, &root, "cron-a");
    let wake = machine.wake(&w, &stand, &root);
    if !cfg!(target_os = "linux") {
        return unobservable(&w, &machine, wake, &commit, "ready");
    }
    let (tree, _) = machine.member(&w);
    git(&tree, &["fetch", "--quiet"]);
    let taken = w.show()["journal"]["tasks"][0].clone();
    assert!(taken["continues"].as_str().unwrap().contains(&commit), "{taken}");
    git(&tree, &["checkout", "--quiet", "--detach", &format!("{commit}^")]);
    let line = format!("This report does not include saved commit {commit}.");
    assert_eq!(machine.report(&w, &head(&tree)), format!("Delivered\n\n{line}"));
    let comments = w.show()["comments"].to_string();
    assert!(comments.contains(&line), "main reads it on the task: {comments}");
    std::fs::write(tree.join("go"), "").unwrap();
    assert_eq!(answered(wake)["act"], "ran");
    assert!(stand.posts(201).is_empty(), "no window opens");
}

#[test]
fn a_live_cron_turn_keeps_its_task_after_its_grant_ends_and_an_old_answer_never_returns_it() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "First");
    let picked = prepare(&w, &root, &project, "Resume");
    let saved = saved_draft(&root);
    let branch = format!("worker/old-worker@{TASK}");
    git(&project, &["push", "--quiet", "origin", &format!("HEAD:refs/heads/{branch}")]);
    resume_ticks(&mut w);
    crate::seat_loop::enable(&w);
    let wait = |key: &str, commit: Option<&str>| w.apply(key, "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":commit}));
    wait("old-wait", Some(&saved));
    answer(&w, "resume-answer", "Go on");
    let owner = Machine { name: "old-worker", root: root.clone() };
    let wake = owner.wake(&w, &stand, &root);
    if !cfg!(target_os = "linux") {
        return unobservable(&w, &owner, wake, &saved, "waiting");
    }
    let (tree, _) = owner.member(&w);
    let prompt = std::fs::read_to_string(tree.join("seen")).unwrap();
    let holds = format!("git merge-base --is-ancestor {saved} origin/{branch}");
    assert!(prompt.contains(&format!("Continue from {saved}:")) && prompt.contains(&format!("only if that successful prune left `origin/{branch}` and `{holds}` succeeds")) && prompt.contains("even if absent on origin") && prompt.contains("refs/heads") && prompt.contains("stale remote-tracking"), "{prompt}");
    git(&tree, &["fetch", "--quiet"]);
    let held = Command::new("git").current_dir(&tree).args(holds.split(' ').skip(1)).status();
    assert_eq!(held.unwrap().code(), Some(1), "the branch moved on without the saved commit");
    git(&tree, &["checkout", "--quiet", "--detach", &saved]);
    assert_eq!(head(&tree), saved);
    assert_eq!(std::fs::read_to_string(tree.join("draft")).unwrap(), "half done");

    let end = |grant: &str| w.apply(&format!("end-{grant}"), "commander", json!({"operation":"revoke","grant":grant,"reason":"The session ended"}));
    end("old-grant");
    settle();
    assert_eq!(phase(&w), "waiting", "its turn is still on the task");
    git(&root, &["clone", "--quiet", "origin.git", "far/project"]);
    for repo in ["origin.git", "far/project"] {
        let absent = Command::new("git").current_dir(root.join(repo))
            .args(["rev-parse", "--verify", "--quiet", &format!("{saved}^{{commit}}")]).status().unwrap();
        assert_eq!(absent.code(), Some(1));
    }
    let stale_origin = root.join("stale-origin.git");
    git(&root, &["init", "--quiet", "--bare", stale_origin.to_str().unwrap()]);
    git(&project, &["push", "--quiet", &format!("file://{}", stale_origin.display()), &format!("{saved}:refs/heads/{branch}")]);
    std::fs::create_dir_all(root.join("stale")).unwrap();
    let stale_project = root.join("stale/project");
    git(&root, &["clone", "--quiet", stale_origin.to_str().unwrap(), stale_project.to_str().unwrap()]);
    git(&stale_origin, &["branch", "-D", &branch]);
    let status = |args: &[&str]| Command::new("git").current_dir(&stale_project).args(args).status().unwrap().code();
    assert_eq!(status(&["merge-base", "--is-ancestor", &saved, &format!("origin/{branch}")]), Some(0), "stale tracking ref satisfies naive ancestry check");
    assert_eq!(status(&["cat-file", "-t", &saved]), Some(0), "stale object remains in object store");
    let local_refs = Command::new("git").current_dir(&stale_project).args(["for-each-ref", "--contains", &saved, "refs/heads"]).output().unwrap();
    assert!(local_refs.status.success() && local_refs.stdout.is_empty(), "stale clone has no local branch for the checkpoint");
    assert_eq!(status(&["fetch", "--prune", "--quiet", "origin"]), Some(0));
    assert_ne!(status(&["merge-base", "--is-ancestor", &saved, &format!("origin/{branch}")]), Some(0), "prune removes stale tracking ref");
    let second = answered(Machine { name: "old-worker", root: root.join("far") }.wake(&w, &stand, &root));
    assert_eq!(second["act"], "idle", "no authority, no second turn: {second}");
    w.apply("late-grant", "commander", json!({"operation":"grant","session":"old-worker","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member"}));
    wait("next-wait", None);
    end("late-grant");
    std::fs::write(tree.join("go"), "").unwrap();
    assert_eq!(answered(wake)["act"], "ran");
    settle();
    assert_eq!(phase(&w), "waiting", "nobody answered the newer wait");
    answer(&w, "next-answer", "Go on again");
    until("the task to become ready", || (phase(&w) == "ready").then_some(()));
    assert_eq!(w.show()["journal"]["tasks"][0]["continues"], *saved);
    assert_eq!(answered(owner.wake(&w, &stand, &root))["act"], "idle");
}

#[test]
fn stale_remote_tracking_does_not_provide_a_local_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let project = project(root, "First");
    let saved = saved_draft(root);
    let branch = "stale@ws-request-task";
    let stale_origin = root.join("stale-origin.git");
    git(root, &["init", "--quiet", "--bare", stale_origin.to_str().unwrap()]);
    git(&project, &["push", "--quiet", &format!("file://{}", stale_origin.display()), &format!("{saved}:refs/heads/{branch}")]);
    std::fs::create_dir_all(root.join("stale")).unwrap();
    let stale_project = root.join("stale/project");
    git(root, &["clone", "--quiet", stale_origin.to_str().unwrap(), stale_project.to_str().unwrap()]);
    git(&stale_origin, &["branch", "-D", branch]);
    let output = |args: &[&str]| Command::new("git").current_dir(&stale_project).args(args).output().unwrap();
    assert_eq!(output(&["merge-base", "--is-ancestor", &saved, &format!("origin/{branch}")]).status.code(), Some(0), "stale tracking ref satisfies naive ancestry check");
    assert_eq!(output(&["cat-file", "-t", &saved]).status.code(), Some(0), "stale object remains in object store");
    let local_refs = output(&["for-each-ref", "--contains", &saved, "refs/heads"]);
    assert!(local_refs.status.success() && local_refs.stdout.is_empty(), "stale clone has no local branch for the checkpoint");
    assert_eq!(output(&["fetch", "--prune", "--quiet", "origin"]).status.code(), Some(0));
    assert_ne!(output(&["rev-parse", "--verify", "--quiet", &format!("origin/{branch}")]).status.code(), Some(0), "prune removes stale tracking ref");
    assert_ne!(output(&["merge-base", "--is-ancestor", &saved, &format!("origin/{branch}")]).status.code(), Some(0), "pruned stale tracking ref no longer satisfies ancestry");
}

#[test]
fn a_clone_without_the_saved_commit_keeps_the_missing_checkpoint_prompt_with_live_authority() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "First");
    let picked = prepare(&w, &root, &project, "Resume");
    let saved = saved_draft(&root);
    let branch = format!("worker/old-worker@{TASK}");
    git(&project, &["push", "--quiet", "origin", &format!("HEAD:refs/heads/{branch}")]);
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":saved}));
    answer(&w, "resume-answer", "Go on");
    resume_ticks(&mut w);
    crate::seat_loop::enable(&w);
    std::fs::create_dir_all(root.join("far")).unwrap();
    git(&root, &["clone", "--quiet", "origin.git", "far/project"]);
    for repo in ["origin.git", "far/project"] {
        let absent = Command::new("git").current_dir(root.join(repo))
            .args(["rev-parse", "--verify", "--quiet", &format!("{saved}^{{commit}}")]).status().unwrap();
        assert_eq!(absent.code(), Some(1));
    }
    let far = Machine { name: "old-worker", root: root.join("far") };
    let wake = far.wake(&w, &stand, &root);
    if !cfg!(target_os = "linux") {
        assert_eq!(answered(wake)["act"], "unobservable");
        return;
    }
    let (tree, _) = far.member(&w);
    let prompt = std::fs::read_to_string(tree.join("seen")).unwrap();
    assert!(prompt.contains(&format!("Continue from {saved}:")) && prompt.contains("authorized repository") && prompt.contains("stale remote-tracking") && prompt.contains("keep one wait naming the repository"), "{prompt}");
    let absent = Command::new("git").current_dir(root.join("far/project"))
        .args(["rev-parse", "--verify", "--quiet", &format!("{saved}^{{commit}}")]).status().unwrap();
    assert_eq!(absent.code(), Some(1));
    std::fs::write(tree.join("go"), "").unwrap();
    let _ = answered(wake);
}

#[test]
fn resume_tick_follows_a_new_main_without_a_restart() {
    let (mut w, _stand, root) = fixture();
    resume_ticks(&mut w);
    let project = project(&root, "First");
    let picked = prepare(&w, &root, &project, "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":"a".repeat(40)}));
    join(&w, "next-main");
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("revoke-main", "commander", json!({"operation":"revoke_commission","commission":"main-commission","reason":"Rotate main"}));
    w.apply("commission-next", "commander", json!({"operation":"commission","role":"main","sessions":["next-main"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Rotate main"}));
    w.apply("bind-next", "next-main", json!({"operation":"bind","commission":"commission-next","generation":0,"session":"next-main","reason":"Rotate main","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    w.apply("end-old-grant", "commander", json!({"operation":"revoke","grant":"old-grant","reason":"The session ended"}));
    w.apply("answer-next", "next-main", json!({"operation":"comment","thread":TASK,"body":"Go on"}));
    until("the new main's resume tick returns the wait", || (phase(&w) == "ready").then_some(()));
}

fn grant_live(w: &Workspace, grant: &str) -> bool {
    w.show()["grants"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["id"] == grant && g["revoked_at"].is_null())
}


#[path = "queue_pass_local.rs"]
mod queue_pass_local;
