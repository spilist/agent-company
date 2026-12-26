use super::*;
use super::super::super::{seat_loop, seat_tick_test::discovery};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Child,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const ACCOUNT: &str = "go:1a40d318853e04e906f7";
const CONTINUE: &str = "Continue from where you left off.";

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

fn quota(id: &str, provider: &str, updated: u64, remaining: f64, reset: Option<u64>) -> Value {
    let mut windows = json!([
        {"label":"5h","remaining":remaining},
        {"label":"7d","remaining":90},
        {"label":"month","remaining":90}
    ]);
    if let Some(reset) = reset {
        windows[0]["resets_at"] = json!(reset);
    }
    json!({"accounts":[{"id":id,"provider":provider,"updated_at":updated,"windows":windows}]})
}

fn wait_script(root: &Path) {
    let path = root.join("bin/opencode");
    crate::fixture::executable::script(
        &path,
        concat!(
            "#!", "/bin/sh\n",
            "if [ \"$1\" = \"models\" ]; then printf '%s\\n' opencode/custom-free opencode-go/custom; exit 0; fi\n",
            "if [ -n \"$OPENCODE_CONFIG_CONTENT\" ]; then printf '%s' \"$OPENCODE_CONFIG_CONTENT\" > .worker/part && mv .worker/part .worker/config; fi\n",
            "printf '%s\\n' \"$@\" > .worker/part && mv .worker/part .worker/seen\n",
            "while [ ! -e \"$HOME/stop-opencode\" ]; do sleep 0.05; done\n",
            "exit 0\n",
        ),
    );
}

struct Fixture {
    w: Workspace,
    stand: Overlord,
    root: PathBuf,
    tree: PathBuf,
    files: PathBuf,
    child: u64,
    entering: Child,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::write(self.root.join("stop-opencode"), "");
        let _ = self.entering.wait();
    }
}

fn world() -> (Workspace, Overlord, PathBuf) {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    wait_script(&root);
    w.start();
    seat_loop::ready_task(&w);
    (w, stand, root)
}

fn automatic(w: &Workspace) -> Command {
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    let args = ["start", store, &w.endpoint, key.to_str().unwrap(), "w5", TASK, "%1"];
    worker(w, "", &args)
}

fn shell(tree: &Path) -> Value {
    pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    )
}

fn succeeded(output: std::process::Output) {
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn says(result: &Value) -> &str {
    result["says"].as_str().unwrap()
}

fn entered(exhaust_entry: bool) -> Fixture {
    let (w, stand, root) = world();
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    stand.set(vec![shell(&tree)]);
    let (stand2, files2, tree2) = (stand.clone(), files.clone(), tree.clone());
    stand.on_create(move || {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            let _ = fs::write(files2.join("agent"), "123");
            stand2.set(vec![pane(
                "%5",
                "opencode",
                "native-free",
                "working",
                json!({"pid":123,"started":6,"cwd":tree2,"task":{"finished_at":null},"delivery":"prompt"}),
            )]);
        });
    });
    succeeded(automatic(&w).output().unwrap());
    if exhaust_entry {
        stand.quotas(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    }
    fs::remove_file(files.join("agent")).unwrap();
    let entering = worker(&w, "%5", &["enter", "w5"]).spawn().unwrap();
    let child = until("the entered child", || {
        let pid = fs::read_to_string(files.join("agent")).ok()?.parse::<u64>().ok()?;
        (pid != 123).then_some(pid)
    });
    until("the entered configuration", || {
        tree.join(".worker/config").exists().then_some(())
    });
    Fixture {
        w,
        stand,
        root,
        tree,
        files,
        child,
        entering,
    }
}

fn taken(exhaust_entry: bool) -> Fixture {
    let f = entered(exhaust_entry);
    f.working();
    let output = f.pass();
    assert_eq!(output["act"], "register", "{output}");
    f.w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":f.w.basis()}),
    );
    f
}

impl Fixture {
    fn pane(&self, state: &str, task: Value) -> Value {
        pane(
            "%5",
            "opencode",
            "native-free",
            state,
            json!({"pid":self.child,"started":6,"cwd":self.tree,"task":task,"delivery":"prompt"}),
        )
    }
    fn working(&self) {
        self.stand.set(vec![self.pane("working", json!({"finished_at":null}))]);
    }
    fn show_limit(&self, kind: &str, after_seq: u64) {
        let now = now_ms();
        self.stand.set(vec![self.pane(
            "idle",
            json!({"finished_at":now,"terminal":{"kind":kind,"after_seq":after_seq,"failed_at":now,"retry_after_ms":1000}}),
        )]);
    }
    fn limit(&self, kind: &str, after_seq: u64) -> Value {
        self.show_limit(kind, after_seq);
        self.pass()
    }
    fn pass(&self) -> Value {
        let output = pass_command(&self.w).output().unwrap();
        serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)))
    }
    fn go_credit(&self, remaining: f64) {
        self.stand.quotas(quota(ACCOUNT, "go", now_ms(), remaining, None));
    }
    fn saved(&self) -> Value {
        read_json(&self.files.join("free-limit.json"))
    }
    fn hold_limit_lock(&self) -> fs::File {
        let guard = fs::File::create(self.files.join("free-limit.lock")).unwrap();
        guard.try_lock().unwrap();
        guard
    }
    fn blocks(&self, reason: &str) {
        let output = self.limit("free_limit", 0);
        assert_eq!(output["standing"], "stalled", "{reason}: {output}");
        assert!(says(&output).contains(reason), "{reason}: {output}");
        let row = self.condition().unwrap_or_else(|| panic!("{reason}: no condition"));
        assert_eq!(row["session"], "w5");
        assert_eq!(row["level"], "attention");
        let summary = row["summary"].as_str().unwrap();
        assert!(summary.contains(reason) && summary.contains("claim:"), "{reason}: {summary}");
        assert!(self.model_posts().is_empty(), "{reason}: {:?}", self.model_posts());
    }
    fn model_posts(&self) -> Vec<Value> {
        let mut posts = Vec::new();
        for status in [200, 409, 500, 502] {
            posts.extend(
                self.stand
                    .posts(status)
                    .into_iter()
                    .filter(|post| post["delivery"] == true && post["model"].is_object()),
            );
        }
        posts
    }
    fn condition(&self) -> Option<Value> {
        self.w.show()["conditions"]
            .as_array()?
            .iter()
            .find(|row| row["subject"] == "Worker w5 free limit")
            .cloned()
    }
}

#[test]
fn only_a_free_limit_with_its_lock_free_switches_once_to_the_verified_go_model() {
    let f = taken(false);
    for kind in ["rate_limit", "go_limit"] {
        let output = f.limit(kind, 0);
        assert_eq!(output["standing"], "stalled", "{output}");
        assert!(!says(&output).contains("OpenCode free limit (429)"), "{output}");
        assert!(f.model_posts().is_empty(), "{kind}: {:?}", f.model_posts());
        assert!(f.condition().is_none(), "{kind}: {:?}", f.condition());
    }
    let guard = f.hold_limit_lock();
    let locked = f.limit("free_limit", 0);
    assert_eq!(locked["standing"], "stalled", "{locked}");
    assert!(!says(&locked).contains("OpenCode free limit (429)"), "{locked}");
    assert!(f.model_posts().is_empty());
    assert!(f.condition().is_none());
    drop(guard);

    fs::write(f.files.join("free-limit.json"), b"{not json").unwrap();
    let output = f.pass();
    assert_eq!(output["standing"], "stalled", "{output}");
    let switched = "switched to opencode-go/custom and queued continuation";
    assert!(says(&output).contains(switched), "{output}");
    let posts = f.model_posts();
    assert_eq!(posts.len(), 1, "{posts:?}");
    let id = posts[0]["id"].as_str().unwrap();
    assert!(id.starts_with("worker-limit-"), "{id}");
    for (field, sent) in [
        ("pane", json!("%5")),
        ("expect_session_id", json!("native-free")),
        ("expect_idle", json!(true)),
        ("model", json!({"providerID":"opencode-go","id":"custom"})),
        ("restore_model", json!({"providerID":"opencode","id":"custom-free"})),
        ("text", json!(CONTINUE)),
    ] {
        assert_eq!(posts[0][field], sent, "{field}");
    }
    assert_eq!(read_json(&f.files.join("worker.json"))["entry_go_fallback"], true);
    let saved = f.saved();
    assert_eq!(saved["episode"], id);
    assert_eq!(saved["state"], "done");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    let second = f.pass();
    assert_eq!(f.model_posts().len(), 1, "a completed episode never posts twice");
    assert!(says(&second).contains(switched), "{second}");
}

#[test]
fn each_missing_ground_blocks_the_switch_and_its_reason_leaves_with_the_worker() {
    let f = taken(true);
    let config = read_json(&f.tree.join(".worker/config"));
    assert_eq!(config["enabled_providers"], json!(["opencode"]));
    f.go_credit(70.0);
    f.blocks("Go was not enabled at entry");
    let path = f.files.join("worker.json");
    let mut enabled = read_json(&path);
    enabled["entry_go_fallback"] = json!(true);
    for (field, value, reason) in [
        ("entry_go_fallback", None, "Go was not recorded at entry"),
        ("go_fallback", Some(false), "Go fallback was not selected for this start"),
        ("go_fallback", None, "no automatic Go fallback is recorded for this start"),
    ] {
        let mut record = enabled.clone();
        match value {
            Some(value) => record[field] = json!(value),
            None => drop(record.as_object_mut().unwrap().remove(field)),
        }
        fs::write(&path, record.to_string()).unwrap();
        f.blocks(reason);
    }
    fs::write(&path, enabled.to_string()).unwrap();

    let now = now_ms();
    let mut failed = quota(ACCOUNT, "go", now, 70.0, None);
    failed["accounts"][0]["error"] = json!("upstream failed");
    for (feed, reason) in [
        (quota(ACCOUNT, "go", now, 0.0, None), "Go balance is exhausted"),
        (quota(ACCOUNT, "go", now - 1_300_000, 70.0, None), "the Go reading is stale"),
        (quota(ACCOUNT, "go", u64::MAX, 70.0, None), "the Go reading is stale"),
        (quota(ACCOUNT, "go", now, 70.0, Some(now / 1000)), "the Go quota reset has passed"),
        (quota("go:other", "go", now, 70.0, None), "no matching Go account in the quota feed"),
        (quota(ACCOUNT, "codex", now, 70.0, None), "the Go account provider does not match"),
        (failed, "the Go quota read failed"),
    ] {
        f.stand.quotas(feed);
        f.blocks(reason);
    }
    f.stand.quota_feed(|| None);
    f.blocks("Go quota feed is unavailable");
    f.go_credit(70.0);
    let db = rusqlite::Connection::open(f.root.join(".local/share/opencode/opencode.db")).unwrap();
    db.execute(
        "UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1",
        [json!({"type":"key","key":"another"}).to_string()],
    )
    .unwrap();
    f.blocks("the OpenCode login no longer matches the start");
    f.stand.extensions(vec![]);
    f.blocks("does not support OpenCode model switches");
    assert_eq!(f.saved()["state"], "blocked");

    fs::write(f.files.join("free-limit.json"), b"{broken").unwrap();
    f.working();
    let clean = f.pass();
    assert_eq!(clean["act"], "wait", "{clean}");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    let saved = f.saved();
    assert_eq!((&saved["condition"], &saved["clean"]), (&json!(false), &json!(true)));

    f.blocks("does not support OpenCode model switches");
    let slots = f.root.join("slots");
    let token = super::worker_roots_test::token_at(&slots, "w5");
    let mut release = Command::new(env!("CARGO_BIN_EXE_ac"));
    release.args(["slot", "release", &token, "--discard"]).env("AC_SLOTS", slots);
    succeeded(release.output().unwrap());
    let ended = pass_command(&f.w).output().unwrap();
    assert!(!ended.status.success(), "the slot is gone, so the pass itself fails");
    assert!(f.condition().is_none(), "the sweep removes the ended reading: {:?}", f.condition());
    assert!(!f.w.credential("w5").exists(), "the sweep removes the ended worker key");
}

#[path = "worker_limit_guard_test.rs"]
mod guard;
#[path = "worker_limit_select_test.rs"]
mod select;
