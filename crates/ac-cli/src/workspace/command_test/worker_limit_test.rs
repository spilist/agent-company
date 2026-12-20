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
    fs::write(
        &path,
        concat!(
            "#!", "/bin/sh\n",
            "if [ \"$1\" = \"models\" ]; then printf '%s\\n' opencode/custom-free opencode-go/custom; exit 0; fi\n",
            "if [ -n \"$OPENCODE_CONFIG_CONTENT\" ]; then printf '%s' \"$OPENCODE_CONFIG_CONTENT\" > .worker/config; fi\n",
            "printf '%s\\n' \"$@\" > .worker/seen\n",
            "while [ ! -e \"$HOME/stop-opencode\" ]; do sleep 0.05; done\n",
            "exit 0\n",
        ),
    )
    .unwrap();
    fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
}

struct Fixture {
    w: Workspace,
    stand: Overlord,
    root: PathBuf,
    name: String,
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

fn record_free_limit_today(root: &Path) {
    let db = rusqlite::Connection::open(root.join(".local/share/opencode/opencode.db")).unwrap();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS session_message(id TEXT, session_id TEXT, type TEXT, seq INTEGER, time_created INTEGER, time_updated INTEGER, data TEXT);",
    )
    .unwrap();
    let now = now_ms() as i64;
    db.execute(
        "INSERT INTO session_message VALUES('m-free','s-free','idle',1,?1,?1,?2)",
        rusqlite::params![
            now,
            json!({"outcome":"failed","error":{"type":"provider.free-limit","status":429}})
                .to_string()
        ],
    )
    .unwrap();
}

fn setup_with(exhausted_select: bool, exhaust_entry: bool, named: bool) -> Fixture {
    setup_mode(exhausted_select, exhaust_entry, named, false, false)
}

fn setup_mode(
    exhausted_select: bool,
    exhaust_entry: bool,
    named: bool,
    free_exhausted: bool,
    stale_record: bool,
) -> Fixture {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let stand = Overlord::start(&w, vec![]);
    discovery::install(&root, &stand, "opencode");
    if free_exhausted {
        let db = rusqlite::Connection::open(root.join(".local/share/opencode/opencode.db")).unwrap();
        db.execute("UPDATE credential SET value=?1 WHERE integration_id='opencode-go'", [json!({"type":"key","key":"previous-account"}).to_string()]).unwrap();
        record_free_limit_today(&root);
        db.execute("UPDATE credential SET value=?1 WHERE integration_id='opencode-go'", [json!({"type":"key","key":"account-private"}).to_string()]).unwrap();
    }
    if exhausted_select {
        stand.quotas(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    }
    wait_script(&root);
    w.start();
    seat_loop::ready_task(&w);
    let tree = root.join("slots/1/tree");
    let files = tree.join(".worker/.ac");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":tree}),
    )]);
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
    let name = "w5".to_owned();
    let store = w.store.to_str().unwrap().to_owned();
    let endpoint = w.endpoint.clone();
    let key = w.credential(STARTER).to_str().unwrap().to_owned();
    let mut start = if named {
        worker(
            &w,
            "",
            &[
                "start",
                &store,
                &endpoint,
                &key,
                &name,
                TASK,
                "opencode:opencode/custom-free",
                "%1",
            ],
        )
    } else {
        worker(
            &w,
            "",
            &["start", &store, &endpoint, &key, &name, TASK, "%1"],
        )
    };
    start.env("HOME", &root);
    if !named {
        start
            .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
            .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free");
    }
    let started = start.output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    if free_exhausted {
        let selected: Value = serde_json::from_slice(&fs::read(files.join("worker.json")).unwrap()).unwrap();
        assert!(selected["free_exhausted"].is_null(), "old login's 429 must not alter selection: {selected}");
    }
    if stale_record {
        let path = files.join("worker.json");
        let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        record["free_exhausted"] = json!(true);
        fs::write(path, record.to_string()).unwrap();
    }
    if exhaust_entry {
        stand.quotas(quota(ACCOUNT, "go", now_ms(), 0.0, None));
    }
    fs::remove_file(files.join("agent")).unwrap();
    let mut entering = worker(&w, "%5", &["enter", &name]);
    entering.env("HOME", &root);
    let entering = entering.spawn().unwrap();
    let child = until("the entered child", || {
        let pid = fs::read_to_string(files.join("agent")).ok()?.parse::<u64>().ok()?;
        (pid != 123).then_some(pid)
    });
    if !named {
        until("the entered configuration", || {
            fs::read(tree.join(".worker/config")).ok().map(|_| ())
        });
    }
    Fixture {
        w,
        stand,
        root,
        name,
        tree,
        files,
        child,
        entering,
    }
}

fn setup() -> Fixture {
    setup_with(false, false, false)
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
    fn limit_pane(&self, kind: &str, now: u64) -> Value {
        self.pane(
            "idle",
            json!({"finished_at":now,"terminal":{"kind":kind,"after_seq":0,"failed_at":now,"retry_after_ms":1000}}),
        )
    }
    fn pass(&self) -> Value {
        let store = self.w.store.to_str().unwrap().to_owned();
        let endpoint = self.w.endpoint.clone();
        let key = self.w.credential(STARTER).to_str().unwrap().to_owned();
        let mut cmd = worker(
            &self.w,
            "",
            &["pass", &store, &endpoint, &key, &self.name],
        );
        cmd.env("HOME", &self.root);
        let output = cmd.output().unwrap();
        let parsed: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
        assert!(
            parsed.is_object(),
            "status {:?}, stdout {:?}, stderr {:?}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        parsed
    }
    fn register(&self) {
        self.working();
        let output = self.pass();
        assert_eq!(output["act"], "register", "{output}");
        assert!(self.w.credential(&self.name).exists());
    }
    fn take(&self) {
        self.w.apply(
            "take",
            &self.name,
            json!({"operation":"take","task":TASK,"expected":self.w.basis()}),
        );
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
    fn limit(&self, kind: &str, now: u64) -> Value {
        self.stand.set(vec![self.limit_pane(kind, now)]);
        self.pass()
    }
    fn reset_quota(&self, feed: Value) {
        self.stand.quotas(feed);
    }
}

#[test]
fn a_revocation_seen_in_the_pending_read_blocks_the_model_switch() {
    let f = setup();
    f.register();
    f.take();
    f.stand.set(vec![f.limit_pane("free_limit", now_ms())]);
    let earlier = f.w.show_as(&f.name);
    f.w.apply("stop", "commander", json!({"operation":"revoke","grant":format!("{}-grant",f.name),"reason":"The worker lost authority"}));
    let later = f.w.show_as(&f.name);
    let path = f.files.join("free-limit.json");
    let state = move || {
        let saved = fs::read(&path).unwrap_or_default();
        if serde_json::from_slice::<Value>(&saved).unwrap_or_default()["state"] == "uncertain" {
            later.clone()
        } else {
            earlier.clone()
        }
    };
    worker_opencode_test::with_state(&f.w, state, |mut cmd| {
        let _ = cmd.env("HOME", &f.root).output().unwrap();
    });
    let saved: Value = serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "blocked");
    assert!(saved["reason"].as_str().unwrap().contains("grant was revoked"));
    assert!(f.model_posts().is_empty());
}

#[test]
fn a_free_limit_switches_once_to_the_verified_go_model_and_shows_no_board_reason() {
    let f = setup();
    f.register();
    f.take();
    fs::write(f.files.join("free-limit.json"), b"{not json").unwrap();
    let now = now_ms();
    let output = f.limit("free_limit", now);
    assert_eq!(output["standing"], "stalled", "{output}");
    let says = output["says"].as_str().unwrap_or_default();
    assert!(
        says.contains("switched to opencode-go/custom and queued continuation"),
        "{says}"
    );
    let posts = f.model_posts();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert_eq!(posts[0]["pane"], "%5");
    assert_eq!(posts[0]["expect_session_id"], "native-free");
    assert_eq!(posts[0]["expect_idle"], true);
    assert_eq!(posts[0]["delivery"], true);
    assert_eq!(
        posts[0]["model"],
        json!({"providerID":"opencode-go","id":"custom"})
    );
    assert_eq!(
        posts[0]["restore_model"],
        json!({"providerID":"opencode","id":"custom-free"})
    );
    assert_eq!(posts[0]["text"], CONTINUE);
    let id = posts[0]["id"].as_str().unwrap();
    assert!(id.starts_with("worker-limit-"), "{id}");
    let record: Value =
        serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["entry_go_fallback"], true);
    let saved: Value =
        serde_json::from_slice(&fs::read(f.files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["episode"], id);
    assert_eq!(saved["state"], "done");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    let second = f.pass();
    assert_eq!(f.model_posts().len(), 1, "a completed episode never posts twice");
    assert!(second["says"].as_str().unwrap_or_default().contains("switched to opencode-go/custom"));
}

#[test]
fn negative_or_unreliable_go_credit_blocks_switch_and_shows_the_reason() {
    let f = setup();
    f.register();
    f.take();
    let now = now_ms();
    let stale = now.saturating_sub(1_300_000);
    let mut failed = quota(ACCOUNT, "go", now, 70.0, None);
    failed["accounts"][0]["error"] = json!("upstream failed");
    let mut overflow = quota(ACCOUNT, "go", u64::MAX, 70.0, None);
    overflow["accounts"][0]["updated_at"] = json!(u64::MAX);
    let cases = [
        ("exhausted", quota(ACCOUNT, "go", now, 0.0, None), "Go balance is exhausted"),
        ("stale", quota(ACCOUNT, "go", stale, 70.0, None), "the Go reading is stale"),
        ("overflow", overflow, "the Go reading is stale"),
        (
            "reset",
            quota(ACCOUNT, "go", now, 70.0, Some(now / 1000)),
            "the Go quota reset has passed",
        ),
        (
            "other account",
            quota("go:other", "go", now, 70.0, None),
            "no matching Go account in the quota feed",
        ),
        (
            "provider",
            quota(ACCOUNT, "codex", now, 70.0, None),
            "the Go account provider does not match",
        ),
        ("failed read", failed, "the Go quota read failed"),
    ];
    for (label, feed, needle) in cases {
        f.reset_quota(feed);
        let output = f.limit("free_limit", now);
        assert_eq!(output["standing"], "stalled", "{label}: {output}");
        let says = output["says"].as_str().unwrap_or_default();
        assert!(says.contains(needle), "{label}: {says}");
        let row = f.condition().unwrap_or_else(|| panic!("{label}: no condition"));
        assert_eq!(row["session"], "w5");
        assert_eq!(row["level"], "attention");
        let summary = row["summary"].as_str().unwrap();
        assert!(summary.contains(needle), "{label}: {summary}");
        assert!(summary.contains("claim:"), "{label}: {summary}");
        assert!(f.model_posts().is_empty(), "{label}: {:?}", f.model_posts());
    }
    let look = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look", &f.w.endpoint])
        .arg(f.w.credential("commander"))
        .env("AC_SLOTS", f.root.join("slots"))
        .output()
        .unwrap();
    assert!(look.status.success());
    assert!(
        String::from_utf8_lossy(&look.stdout)
            .contains("condition Worker w5 free limit attention"),
        "{}",
        String::from_utf8_lossy(&look.stdout)
    );
    f.working();
    let clean = f.pass();
    assert_ne!(clean["act"], "look", "{clean}");
    assert!(f.condition().is_none(), "{:?}", f.condition());
    assert!(f.model_posts().is_empty());
}

#[path = "worker_limit_guard_test.rs"]
mod guard;
#[path = "worker_limit_select_test.rs"]
mod select;

#[test]
fn previous_account_limit_does_not_start_new_account_on_go() {
    let f = setup_mode(false, false, false, true, false);
    let record: Value =
        serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert!(record["free_exhausted"].is_null());
    assert_eq!(record["go_fallback"], true);
    assert_eq!(record["entry_go_fallback"], true);
    let config: Value =
        serde_json::from_slice(&fs::read(f.tree.join(".worker/config")).unwrap()).unwrap();
    assert_eq!(
        config,
        json!({"model":"opencode/custom-free","small_model":"opencode/custom-free","enabled_providers":["opencode","opencode-go"]})
    );
}

#[test]
fn stale_exhaustion_record_cannot_start_on_go() {
    let f = setup_mode(false, false, false, false, true);
    let config: Value = serde_json::from_slice(&fs::read(f.tree.join(".worker/config")).unwrap()).unwrap();
    assert_eq!(config["model"], "opencode/custom-free");
    let record: Value = serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert!(record["free_exhausted"].is_null());
}
