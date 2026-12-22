use super::{Overlord, until};
use serde_json::Value;

pub(crate) fn opencode_login(root: &std::path::Path) {
    let dir = root.join(".local/share/opencode");
    std::fs::create_dir_all(&dir).unwrap();
    let db = rusqlite::Connection::open(dir.join("opencode.db")).unwrap();
    db.execute_batch(
        "DROP TABLE IF EXISTS credential;
         CREATE TABLE credential(integration_id TEXT, active INTEGER, value TEXT);
         INSERT INTO credential VALUES('opencode-go',1,'{\"type\":\"key\",\"key\":\"account-private\"}');",
    )
    .unwrap();
}

pub(crate) fn worker_record(stand: &Overlord, task: &str) -> (Value, Value) {
    let created = until("worker window", || stand.posts(201).first().cloned());
    let record: Value = serde_json::from_str(created["record"].as_str().unwrap()).unwrap();
    assert_eq!(record["task"], task);
    (created, record)
}

pub(crate) fn worker_entry(stand: &Overlord) -> Value {
    until("worker entry", || {
        stand.posts(200).into_iter().find(|p| {
            p["text"]
                .as_str()
                .is_some_and(|s| s.contains(" worker enter ar-"))
        })
    })
}

/// Waits until the resume loop has registered a started worker. The loop rests up to a minute on a
/// quiet store and nothing else registers one, so the start itself must have ended that rest.
pub(crate) fn registered(w: &super::Workspace, name: &str) {
    let began = std::time::Instant::now();
    until("worker registration", || {
        w.credential(name).exists().then_some(())
    });
    let waited = began.elapsed();
    assert!(waited.as_secs() < 25, "registered only after {waited:?}");
}

pub(crate) fn assert_worker_taken(task: &Value, name: &str) {
    assert_eq!(task["state"]["phase"], "running");
    assert_eq!(task["state"]["generation"], 2);
    assert_eq!(
        task["sorties"].as_array().unwrap().last().unwrap()["owner"],
        name
    );
}

pub(crate) fn main_pending(w: &super::Workspace, task: &str) -> u64 {
    w.show()["delivery"]["pending"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["thread"] == task && p["session"] == "z-main")
        .map_or(0, |p| {
            p["count"].as_u64().unwrap() - p["commander"].as_array().map_or(0, |a| a.len() as u64)
        })
}

pub(crate) fn age_worker_start(files: &std::path::Path, at: u64) {
    let worker = files.join("worker.json");
    if worker.exists() {
        std::fs::OpenOptions::new()
            .write(true)
            .open(worker)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_millis(at))
            .unwrap();
    }
}

pub(crate) fn age_started(w: &super::Workspace, files: &std::path::Path, task: &str) -> u64 {
    let at = age_take(w, task);
    age_worker_start(files, at);
    at
}

pub(crate) fn age_take(w: &super::Workspace, task: &str) -> u64 {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE tasks SET document=json_set(document, '$.sorties[#-1].recorded_at',
        strftime('%Y-%m-%dT%H:%M:%fZ','now','-30 minutes')) WHERE id=?1",
            [task]
        )
        .unwrap(),
        1
    );
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64 - 1_400_000
}

pub(crate) fn pass_standing(output: std::process::Output) -> Value {
    let standing: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let fine = !standing.is_null() && standing["act"] != "look";
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code() == Some(0), fine, "{said}");
    standing["standing"].clone()
}

pub(crate) fn check_limits(
    w: &mut super::Workspace,
    stand: &Overlord,
    peer: Option<&str>,
    restart: impl Fn(&mut super::Workspace),
    files: &std::path::Path,
    mut pane: Value,
    pass: impl Fn(&super::Workspace) -> std::process::Output,
) {
    use rusqlite::OptionalExtension;
    use serde_json::json;
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    age_worker_start(files, now.saturating_sub(1_400_000));
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let receipts = || {
        db.prepare(
            "SELECT key FROM workspace_requests WHERE key LIKE 'worker-limit-%' ORDER BY sequence",
        )
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    };
    let observe = |w: &super::Workspace| {
        let out = pass(w);
        let Some(name) = peer else {
            return (out, None);
        };
        let tick: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(tick["reserve"]["act"], "busy", "{tick}");
        let worker = peer_entry(&tick, name);
        assert_eq!(tick["act"] == "look", worker["act"] == "look", "{tick}");
        assert_eq!(out.status.success(), tick["act"] != "look", "{tick}");
        (out, Some(worker))
    };
    let session = pane["session_id"].clone();
    let step = |w: &super::Workspace, sample: Value| {
        let idle = sample["session_id"] == session
            && sample["state"] == "idle"
            && sample["state_approx"] != true;
        stand.set(vec![sample]);
        let (out, worker) = observe(w);
        let result =
            worker.unwrap_or_else(|| serde_json::from_slice(&out.stdout).unwrap_or_default());
        assert!(
            matches!(result["act"].as_str(), Some("look" | "wait")),
            "{result} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.success(), result["act"] == "wait");
        assert!(result["standing"].is_string(), "{result}");
        if idle {
            assert_eq!(result["standing"], "stalled", "{result}");
        }
    };
    let view = w.show();
    let ours = |s: &Value| {
        view["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == s["owner"] && x["provider_session"] == session)
    };
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    let (task, sortie) = tasks
        .iter()
        .find_map(|t| {
            let current = t["sorties"]
                .as_array()?
                .iter()
                .find(|s| s["id"] == t["current_sortie"])?;
            ours(current).then_some((t, current))
        })
        .unwrap();
    let id = task["id"].as_str().unwrap();
    let kind = if peer.is_some() {
        "free_limit"
    } else {
        "go_limit"
    };
    let episode_key = |after_seq: u64| {
        let episode = format!("{}:{kind}:{after_seq}", sortie["id"].as_str().unwrap());
        let hash: String = <sha2::Sha256 as sha2::Digest>::digest(episode)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("worker-limit-{hash}")
    };
    // Exercise the same key as the valid limit before the first idle
    // observation lets delivery acknowledge a message between reject's two reads.
    let key = episode_key(0);
    for failed_at in [1, now + 1] {
        let limit = json!({"kind":kind,"after_seq":0,"failed_at":failed_at,"finished_at":now,"provider_session":session});
        w.reject(&key, sortie["owner"].as_str().unwrap(), json!({"operation":"wait","task":task["id"],"expected":sortie["basis"],"sortie":sortie["id"],"uncertain":true,"reason":"","resume_when":"","worker_limit":limit}));
    }
    assert!(receipts().is_empty());
    step(w, pane.clone());
    let finish = age_take(w, id);
    age_worker_start(files, finish);
    let idle = |at| {
        let mut sample = pane.clone();
        sample["task"] = json!({"finished_at":at});
        sample
    };
    let mut other = idle(finish);
    other["session_id"] = json!("other");
    step(w, other);
    assert_eq!(main_pending(w, id), 0);
    step(w, idle(finish));
    step(w, idle(finish));
    assert_eq!(main_pending(w, id), 1);
    let mut busy = idle(finish);
    busy["state"] = json!("working");
    busy["task"] = Value::Null;
    step(w, busy);
    step(w, idle(finish));
    assert_eq!(
        main_pending(w, id),
        0,
        "same completion cannot reopen after work"
    );
    step(w, idle(finish + 1));
    step(w, idle(finish));
    assert_eq!(
        main_pending(w, id),
        1,
        "late samples cannot retire newer observations"
    );
    let mut asked = idle(finish + 3);
    asked["state"] = json!("needs_you");
    asked["pending_questions"] = json!(1);
    step(w, asked);
    step(w, idle(finish + 2));
    assert_eq!(
        main_pending(w, id),
        0,
        "a superseded completion cannot reopen"
    );
    step(w, idle(finish + 3));
    let main = super::pane("%90", "claude", "main", "idle", json!({}));
    let matching = |posts: Vec<Value>, needle: &str| {
        posts
            .into_iter()
            .filter(|p| p["text"].as_str().is_some_and(|body| body.contains(needle)))
            .collect::<Vec<_>>()
    };
    let delivered = |needle: &str, index: usize| {
        until(needle, || {
            let posts = stand.posts(200);
            if let Some(previous) = posts.iter().rev().find(|p| p["pane"] == "%90") {
                let mut seen = main.clone();
                seen["latest_request"] = previous["text"].clone();
                stand.set(vec![seen]);
            }
            matching(posts, needle).get(index).cloned()
        })
    };
    // Once all receipts are seen, a healthy dispatcher can stop polling.
    let seen = |post: &Value| {
        let id = post["id"].as_str().unwrap();
        until("main observed this delivery", || {
            db.query_row(
                "SELECT 1 FROM workspace_deliveries WHERE id=?1 AND session='z-main' AND seen_at IS NOT NULL AND problem IS NULL",
                [id], |_| Ok(()),
            ).optional().unwrap()
        });
    };
    let stalled = "was observed idle";
    stand.set(vec![main.clone()]);
    if peer.is_some() {
        restart(w);
    }
    let wake = delivered(stalled, 0);
    assert_eq!(wake["pane"], "%90");
    seen(&wake);
    let latest: String = db.query_row(
        "SELECT id FROM workspace_comments WHERE thread=?1 AND id GLOB 'worker-idle-*' ORDER BY sequence DESC LIMIT 1",
        [id], |row| row.get(0)
    ).unwrap();
    let body = wake["text"].as_str().unwrap();
    assert!(
        body.contains(&latest) && body.matches(stalled).count() == 1,
        "{body}"
    );
    assert_eq!(w.basis_for(id), sortie["basis"]);
    pane["task"] = json!({"finished_at":now,"terminal":{"kind":kind,"after_seq":0,"failed_at":now,"retry_after_ms":16628000,"message":"private"}});
    for (key, value) in [
        ("session_id", json!("foreign")),
        ("state", json!("working")),
        ("state_approx", json!(true)),
    ] {
        let mut wrong = pane.clone();
        wrong[key] = value;
        step(w, wrong);
    }
    for terminal in [
        json!({"kind":kind,"failed_at":1,"after_seq":0}),
        json!({"kind":"rate_limit","failed_at":now,"after_seq":0}),
        json!({"kind":kind,"failed_at":now+1,"after_seq":0}),
        json!({"kind":"unknown","failed_at":now,"after_seq":0}),
        Value::Null,
    ] {
        let mut wrong = pane.clone();
        wrong["task"]["terminal"] = terminal;
        step(w, wrong);
    }
    db.execute_batch("CREATE TRIGGER refuse_limit BEFORE INSERT ON workspace_comments WHEN NEW.id LIKE 'worker-limit-%' BEGIN SELECT RAISE(IGNORE); END;").unwrap();
    stand.set(vec![pane.clone()]);
    let (refused, worker) = observe(w);
    assert!(!refused.status.success());
    if let Some(worker) = worker {
        assert_eq!(worker["act"], "look");
        assert!(
            worker["says"]
                .as_str()
                .unwrap()
                .contains("notice was not recorded"),
            "{worker}"
        );
    }
    let error = String::from_utf8_lossy(&refused.stderr);
    assert!(error.contains("notice was not recorded"), "{error}");
    assert!(receipts().is_empty());
    db.execute_batch("DROP TRIGGER refuse_limit").unwrap();
    step(w, pane.clone());
    assert_eq!(receipts(), [key.as_str()]);
    let limit = if peer.is_some() {
        "OpenCode free limit (429)"
    } else {
        "OpenCode Go limit (429)"
    };
    until(limit, || {
        let blocked = w.show()["home"]["blocked"].to_string();
        blocked.contains(limit).then_some(())
    });
    restart(w);
    step(w, pane.clone());
    let mut repeated = pane.clone();
    let later = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    repeated["task"]["terminal"]["failed_at"] = json!(later);
    repeated["task"]["finished_at"] = json!(later);
    repeated["task"]["terminal"]["retry_after_ms"] = json!(16000000);
    step(w, repeated);
    assert_eq!(receipts(), [key.as_str()]);
    let mut recovered = pane.clone();
    recovered["task"]["terminal"] = json!({"kind":"resolved"});
    step(w, recovered);
    assert_eq!(receipts(), [key.as_str()]);
    stand.set(vec![main.clone()]);
    let post = delivered(limit, 0);
    let blocked = w.show()["home"]["blocked"].to_string();
    assert!(!blocked.contains(limit), "{blocked}");
    assert_eq!(post["pane"], "%90");
    let text = post["text"].as_str().unwrap();
    assert!(
        text.contains("16628000") && text.contains("quota reset") && !text.contains("private"),
        "{text}"
    );
    restart(w);
    seen(&post);
    assert_eq!(matching(stand.posts(200), limit).len(), 1);
    let next_seq = 1145;
    pane["task"]["terminal"]["after_seq"] = json!(next_seq);
    pane["task"]["terminal"]["retry_after_ms"] = json!(90000);
    step(w, pane.clone());
    step(w, pane);
    assert_eq!(receipts(), [key, episode_key(next_seq)]);
    stand.set(vec![main.clone()]);
    let second = delivered(limit, 1);
    assert_eq!(second["pane"], "%90");
    assert!(second["text"].as_str().unwrap().contains("90000 ms"));
    seen(&second);
    assert_eq!(matching(stand.posts(200), limit).len(), 2);
    assert_eq!(matching(stand.posts(200), stalled).len(), 1);
}

impl super::Stand {
    pub(super) fn quota_reply(&self) -> Option<Value> {
        if let Some(feed) = &self.quota {
            return feed();
        }
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
        let remaining = if self.quota_exhausted { 0 } else { 75 };
        Some(
            serde_json::json!({"accounts":[{"id":"codex:1a40d318853e04e906f7","provider":"codex","updated_at":now,"windows":[{"remaining":remaining}]}]}),
        )
    }
}

impl Overlord {
    pub(crate) fn requested_window(&self) -> bool {
        let stand = self.0.lock().unwrap();
        stand.lost.is_some() || stand.posts.iter().any(|post| post.1 == 201)
    }
    pub(crate) fn on_create(&self, change: impl FnOnce() + Send + 'static) {
        self.0.lock().unwrap().on_create = Some(Box::new(change));
    }
    pub(crate) fn quota_exhausted(&self, exhausted: bool) {
        self.0.lock().unwrap().quota_exhausted = exhausted;
    }
    pub(crate) fn quota_feed(&self, feed: impl Fn() -> Option<Value> + Send + 'static) {
        self.0.lock().unwrap().quota = Some(Box::new(feed));
    }
    pub(crate) fn quotas(&self, snapshot: Value) {
        self.quota_feed(move || Some(snapshot.clone()));
    }
}
/// The tick's entry for the worker NAME.
pub(crate) fn peer_entry(tick: &Value, name: &str) -> Value {
    let workers = tick["workers"].as_array().unwrap();
    workers
        .iter()
        .find(|w| w["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("{name} is missing from {tick}"))
}
