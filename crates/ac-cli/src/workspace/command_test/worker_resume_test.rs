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

fn prepare(w: &Workspace, root: &Path, project: &Path, title: &str) -> Value {
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac":project}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("codex-home")).unwrap();
    std::fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":title,"body":"Continue work","requirements":"Finished","consumer":"commander","session":null}));
    for name in ["z-main", "old-worker"] {
        w.apply(name, "commander", json!({"operation":"register","session":name,"engine":"codex","provider_session":name,"label":name}));
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(name)
                .output()
                .unwrap()
                .status
                .success()
        );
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

fn resume_ticks(w: &mut Workspace, root: &Path) {
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
}

fn slot(root: &Path, args: &[&str]) -> Value {
    let mut ac = Command::new(env!("CARGO_BIN_EXE_ac"));
    ac.arg("slot").args(args).env("AC_SLOTS", root.join("slots")).env("AC_SLOT_COUNT", "5");
    let output = ac.output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn saved_draft(root: &Path, merged: bool) -> String {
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
    if merged {
        git(&project, &["merge", "--quiet", "--ff-only", &saved]);
    }
    git(&project, &["commit", "--quiet", "--allow-empty", "-m", "Newer main"]);
    git(&project, &["push", "--quiet", &format!("file://{}/origin.git", root.display()), "HEAD"]);
    saved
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
        w.apply(name, "commander", json!({"operation":"register","session":name,"engine":"codex","provider_session":name,"label":name}));
        let mut key = Command::new(env!("CARGO_BIN_EXE_ac"));
        let key = key.args(["workspace", "key"]).arg(&w.store).arg(name).output();
        assert!(key.unwrap().status.success());
        w.apply(&format!("{name}-work"), "commander", json!({"operation":"grant","session":name,"scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member"}));
        std::fs::create_dir_all(root.join("bin")).unwrap();
        crate::fixture::executable::script(root.join("bin/codex"), super::AGENT);
        let machine = root.join(name);
        std::fs::create_dir(&machine).unwrap();
        git(&machine, &["clone", "--quiet", root.join("origin.git").to_str().unwrap(), "project"]);
        Self {
            name,
            root: machine,
        }
    }

    fn wake(&self, w: &Workspace, root: &Path) -> std::process::Child {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "cron"])
            .arg(self.root.join("state"))
            .arg(&w.endpoint)
            .arg(w.credential(self.name))
            .arg(self.root.join("project"))
            .arg("codex")
            .env("PATH", format!("{}:/usr/bin:/bin", root.join("bin").display()))
            .env("AC_SLOTS", self.root.join("slots"))
            .env("AC_WORKER_LOADAVG_FILE", "/nonexistent")
            .env("HOME", &self.root)
            .env("AC_SLOT_COUNT", "2")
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

    fn take(&self, w: &Workspace, key: &str) -> Command {
        let take = json!({"operation":"take","task":TASK,"expected":w.basis()});
        let mut take = w.command(&format!("{}-{key}", self.name), self.name, take);
        take.stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        take
    }

    fn report(&self, w: &Workspace, commit: &str) -> String {
        let _ = std::fs::remove_file(w.store.join("report-commit-fixture"));
        let branch = format!("{commit}:refs/heads/worker/{}@{TASK}", self.name);
        git(&self.root.join("slots/1/tree"), &["push", "--quiet", "origin", &branch]);
        let sortie = w.show()["journal"]["tasks"][0]["current_sortie"].clone();
        w.apply(&format!("{}-report", self.name), self.name, json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Delivered","evidence":[{"reference":"fixture","observation":"Done"}],"commit":commit}));
        let task = w.show()["journal"]["tasks"][0].clone();
        assert!(task.get("continues").is_none(), "{task}");
        task["reports"][1]["summary"].as_str().unwrap().to_owned()
    }
}

fn broken_worker(root: &Path) {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(b"unrelated");
    let hex: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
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

#[test]
fn one_scheduled_member_continues_the_saved_commit_of_an_answered_wait_another_session_left() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "First");
    let picked = prepare(&w, &root, &project, "Resume");
    let saved = saved_draft(&root, false);
    broken_worker(&root);
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":saved}));
    w.apply("ended", "commander", json!({"operation":"revoke","grant":"old-grant","reason":"The session ended"}));
    resume_ticks(&mut w, &root);
    crate::seat_loop::enable(&w);
    let machines = ["cron-a", "cron-b"].map(|name| Machine::new(&w, &root, name));
    settle();
    assert_eq!(phase(&w), "waiting", "nobody answered");
    assert_eq!(answered(machines[0].wake(&w, &root))["act"], "idle");
    let claim = slot(&root, &["claim", project.to_str().unwrap(), "old-worker"]);
    let answer = |key: &str, body: &str| {
        w.apply(key, "z-main", json!({"operation":"comment","thread":TASK,"body":body}));
    };
    let told = || w.show()["comments"].to_string().contains(&format!("saved commit {saved} is not on origin"));
    answer("resume-answer", "Use the blue one");
    settle();
    assert!(phase(&w) == "waiting" && !told(), "a live worker holds the task");
    slot(&root, &["release", claim["token"].as_str().unwrap()]);
    until("the unpushed draft to be named", || told().then_some(()));
    settle();
    assert_eq!(phase(&w), "waiting", "an unpushed draft is never started over");
    assert_eq!(answered(machines[0].wake(&w, &root))["act"], "idle");
    git(&project, &["push", "--quiet", "origin", "worker/old-worker@ws-request-task"]);
    answer("pushed-answer", "Pushed");
    until("the answered wait to become ready", || (phase(&w) == "ready").then_some(()));

    let wakes = machines.each_ref().map(|machine| machine.wake(&w, &root));
    let members = machines.each_ref().map(|machine| machine.member(&w));
    let before = members.each_ref().map(|(tree, _)| head(tree));
    assert!(before.iter().all(|head| *head != saved));
    assert!(members.iter().all(|(_, read)| read.to_string().contains("Use the blue one")));
    let kept = |read: &Value| read["journal"]["tasks"][0]["continues"] == *saved;
    assert!(members.iter().all(|(_, read)| kept(read)), "{members:?}");
    let overlapping = answered(machines[0].wake(&w, &root));
    assert_eq!(overlapping["act"], "covered", "{overlapping}");
    let retry = json!({"operation":"take","task":TASK,"expected":w.basis()});
    let takes = machines.each_ref().map(|machine| machine.take(&w, "take").spawn().unwrap());
    let takes = takes.map(|take| take.wait_with_output().unwrap());
    let won = takes.each_ref().map(|take| take.status.success());
    assert!(won[0] != won[1], "exactly one take wins: {takes:?}");
    let winner = usize::from(won[1]);
    let receipt: Value = serde_json::from_slice(&takes[winner].stdout).unwrap();
    let said = format!("Continue from {saved}: git fetch, then check it out before working.");
    assert_eq!(receipt["result"]["continues"], said, "{receipt}");
    let machine = &machines[winner];
    let mut retried = w.command(&format!("{}-take", machine.name), machine.name, retry);
    let retried = retried.output().unwrap();
    assert_eq!(retried.stdout, takes[winner].stdout, "a lost reply is read again");
    let tree = &members[winner].0;
    git(tree, &["fetch", "--quiet"]);
    git(tree, &["checkout", "--quiet", "--detach", &saved]);
    assert_eq!(std::fs::read_to_string(tree.join("draft")).unwrap(), "half done");
    git(tree, &["commit", "--quiet", "--allow-empty", "-m", "Finished"]);
    let generation = w.basis()["generation"].clone();
    assert_eq!((phase(&w), generation), (json!("running"), json!(2)));
    assert_eq!(machine.report(&w, &head(tree)), "Delivered");
    for (wake, (tree, _)) in wakes.into_iter().zip(&members) {
        std::fs::write(tree.join("go"), "").unwrap();
        let wake = answered(wake);
        assert_eq!(wake["act"], "ran", "{wake}");
    }
    let view = w.show();
    assert_eq!(view["journal"]["tasks"][0]["sorties"][1]["owner"], machines[winner].name);
    assert!(stand.posts(201).is_empty(), "no window opens");
}

#[test]
fn a_standing_session_keeps_its_answered_wait_for_its_own_next_wake() {
    let (mut w, _stand, root) = fixture();
    let picked = prepare(&w, &root, &project(&root, "First"), "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false}));
    w.apply("resume-answer", "z-main", json!({"operation":"comment","thread":TASK,"body":"Continue"}));
    resume_ticks(&mut w, &root);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(phase(&w), "waiting");
}

fn opened_restart(w: &Workspace, root: &Path, trigger: &str, report: &str, commit: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(TASK.as_bytes());
    let hex: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let name = format!("ar-{hex}-2");
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS attempts(task TEXT PRIMARY KEY,report TEXT NOT NULL,trigger TEXT NOT NULL,last TEXT NOT NULL,count INTEGER NOT NULL) STRICT;").unwrap();
    db.execute("INSERT INTO attempts VALUES(?1,?2,?3,'2',1)", [TASK, report, trigger]).unwrap();
    let project = root.join("project");
    git(&project, &["checkout", "--quiet", "--detach", commit]);
    std::fs::create_dir_all(root.join("bin")).unwrap();
    crate::fixture::executable::script(root.join("bin/codex"), super::AGENT);
    let started = super::begin(w, &name, "codex", "%1").output().unwrap();
    assert!(started.status.success(), "{}", String::from_utf8_lossy(&started.stderr));
    git(&project, &["checkout", "--quiet", "-"]);
    let path = root.join("slots/1/tree/.worker/.ac/worker.json");
    let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    record["resume_report"] = json!(report);
    record["resume_trigger"] = json!(trigger);
    std::fs::write(path, record.to_string()).unwrap();
    name
}

#[test]
fn an_opened_restart_registers_and_reports_as_a_hand_start() {
    let (w, stand, root) = fixture();
    let picked = prepare(&w, &root, &project(&root, "First"), "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false}));
    w.apply("answer", "z-main", json!({"operation":"comment","thread":TASK,"body":"Continue"}));
    let cwd = root.join("slots/1");
    stand.set(vec![pane("%5", "shell", "", "running", json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}))]);
    let name = opened_restart(&w, &root, "answer", "ws-old-wait", "HEAD");
    std::fs::write(cwd.join("tree/.worker/.ac/agent"), "123").unwrap();
    stand.set(vec![pane("%5", "codex", "native", "running", json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}))]);
    assert!(super::worker_ended_test::pass_raw(&w, &name).status.success());
    let taken = w.apply("resumed-take", &name, json!({"operation":"take","task":TASK,"expected":w.basis()}));
    assert_eq!(w.basis()["generation"], 2);
    let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE IF NOT EXISTS seat_starts(name TEXT, task TEXT, state TEXT);").unwrap();
    w.apply("resumed-report", &name, json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":taken["result"]["key"],"summary":"Delivered","evidence":[{"reference":"fixture","observation":"Done"}]}));
    let view = w.show();
    let agents = view["seat"]["machines"][0]["agents"].as_array().unwrap();
    let codex = agents.iter().find(|agent| agent["name"] == "codex").unwrap();
    assert_eq!(codex["last"]["task"], TASK);
    assert_eq!(codex["last"]["seat_start"], false);
    assert_ne!(codex["pickup"], "in_use");
}

fn request_repair(w: &Workspace) {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(format!("{TASK}:ws-old-report").as_bytes());
    let hex: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
    w.apply(
        &format!("repair-{hex}"),
        STARTER,
        json!({"operation":"comment","thread":TASK,"body":"Repair the reported commit"}),
    );
}

#[test]
fn a_repair_waits_for_the_reporting_worker_to_leave_and_continues_its_commit() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "Reported work");
    let picked = prepare(&w, &root, &project, "Repair");
    let commit = saved_draft(&root, true);
    let known = Command::new("git").arg("-C").arg(&project).args(["branch", "-r"]).output();
    assert!(known.unwrap().stdout.is_empty(), "the controller has not fetched main");
    w.apply("old-report", "old-worker", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Reported","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit}));
    let claim = slot(&root, &["claim", project.to_str().unwrap(), "old-worker"]);
    let cwd = root.join("slots/1");
    let files = cwd.join("tree/.worker/.ac");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("worker.json"), json!({"task":TASK,"agent":"codex","pane":"%4","pid":77,"started":5,"cwd":cwd,"seat_start":false}).to_string()).unwrap();
    let live = |delivery: &str| pane("%4", "codex", "old-worker", "working", json!({"pid":77,"started":5,"cwd":cwd,"delivery":delivery}));
    request_repair(&w);
    resume_ticks(&mut w, &root);
    crate::seat_loop::enable(&w);
    for delivery in ["none", "unknown"] {
        stand.set(vec![live(delivery)]);
        settle();
        let view = w.show();
        let task = &view["journal"]["tasks"][0];
        assert_eq!(task["state"]["phase"], "reported", "{delivery}");
        assert_eq!(task["sorties"][0]["owner"], "old-worker");
        assert_eq!(slot(&root, &["list"])["slots"][0]["owner"], "old-worker");
        assert!(grant_live(&w, "old-grant"));
    }
    stand.set(vec![]);
    slot(&root, &["release", claim["token"].as_str().unwrap()]);
    until("the repair to become ready", || (phase(&w) == "ready").then_some(()));
    assert_eq!(w.show()["threads"][0]["route_role"], "main");
    let machine = Machine::new(&w, &root, "cron-a");
    let wake = machine.wake(&w, &root);
    let (tree, _) = machine.member(&w);
    git(&tree, &["merge-base", "--is-ancestor", &commit, "HEAD"]);
    let taken = machine.take(&w, "take").output().unwrap();
    let taken: Value = serde_json::from_slice(&taken.stdout).unwrap();
    assert!(taken["result"]["continues"].as_str().unwrap().contains(&commit), "{taken}");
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
fn a_worker_that_arrives_while_the_saved_commit_is_fetched_keeps_the_task() {
    let (mut w, _stand, root) = fixture();
    let project = project(&root, "First");
    let picked = prepare(&w, &root, &project, "Resume");
    let saved = saved_draft(&root, false);
    git(&project, &["push", "--quiet", "origin", "worker/old-worker@ws-request-task"]);
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":saved}));
    w.apply("ended", "commander", json!({"operation":"revoke","grant":"old-grant","reason":"The session ended"}));
    let (asked, go) = (root.join("fetching"), root.join("fetched"));
    let paused = format!(": > {}; until test -e {}; do :; done; git-upload-pack", asked.display(), go.display());
    git(&project, &["config", "remote.origin.uploadpack", &paused]);
    resume_ticks(&mut w, &root);
    w.apply("resume-answer", "z-main", json!({"operation":"comment","thread":TASK,"body":"Go on"}));
    until("the fetch to start", || asked.exists().then_some(()));
    let claim = slot(&root, &["claim", project.to_str().unwrap(), "old-worker"]);
    std::fs::write(&go, "").unwrap();
    settle();
    assert_eq!(phase(&w), "waiting", "the late worker holds the task");
    let ledger = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    let retry = || ledger.execute("UPDATE start_waits SET deadline=0", []).unwrap();
    std::fs::remove_file(&asked).unwrap();
    std::fs::remove_file(&go).unwrap();
    slot(&root, &["release", claim["token"].as_str().unwrap()]);
    retry();
    until("the second fetch to start", || asked.exists().then_some(()));
    w.apply("late-grant", "commander", json!({"operation":"grant","session":"old-worker","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing member"}));
    std::fs::write(&go, "").unwrap();
    settle();
    assert_eq!(phase(&w), "waiting", "a session that wakes by itself keeps the task");
    w.apply("late-end", "commander", json!({"operation":"revoke","grant":"late-grant","reason":"The session ended"}));
    retry();
    until("the task to become ready", || (phase(&w) == "ready").then_some(()));
}

fn grant_live(w: &Workspace, grant: &str) -> bool {
    w.show()["grants"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["id"] == grant && g["revoked_at"].is_null())
}

#[path = "revised_wait.rs"]
mod revised_wait;
#[path = "revised_repair.rs"]
mod revised_repair;

#[path = "queue_pass_local.rs"]
mod queue_pass_local;
