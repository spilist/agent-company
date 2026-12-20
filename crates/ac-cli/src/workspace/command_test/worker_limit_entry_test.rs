use super::stop::private_agent_quit;
use super::mac::comments;
use super::*;

fn private_next_entry(case: &str) {
    let mut f = setup();
    f.stand.mac();
    f.register();
    f.take();
    if case == "positive" {
        fs::write(f.tree.join("carry.txt"), "resume me").unwrap();
    }
    let _ = f.limit("free_limit", now_ms());
    private_agent_quit(&mut f);
    let mut released = f.pass();
    if case == "positive" && released["act"] == "look" {
        released = f.pass();
    }
    assert_eq!(released["act"], "release", "{released}");
    assert_eq!(f.w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
    assert_eq!(comments(&f).len(), 1);
    f.stand.mac();
    f.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":f.tree}),
    )]);
    let (stand2, files2, tree2) = (f.stand.clone(), f.files.clone(), f.tree.clone());
    f.stand.on_create(move || {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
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
    let store = f.w.store.to_str().unwrap().to_owned();
    let key = f.w.credential(STARTER).to_str().unwrap().to_owned();
    let started = worker(
        &f.w,
        "",
        &["start", &store, &f.w.endpoint, &key, "w6", TASK, "%1"],
    )
    .env("HOME", &f.root)
    .env("AC_WORKER_MODEL_OPENCODE", "opencode-go/custom")
    .env("AC_WORKER_FREE_MODEL_OPENCODE", "opencode/custom-free")
    .output()
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let record: Value =
        serde_json::from_slice(&fs::read(f.files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(record["agent"], "opencode");
    assert_eq!(record["free_exhausted"], true, "{record}");
    assert_eq!(record["go_fallback"], true);
    fs::remove_file(f.files.join("agent")).unwrap();

    let _ = fs::remove_file(f.tree.join(".worker/config"));
    let _ = fs::remove_file(f.files.join("status"));
    match case {
        "stale" => f.reset_quota(quota(ACCOUNT, "go", now_ms() - 1_300_000, 80.0, None)),
        "exhausted" => f.reset_quota(quota(ACCOUNT, "go", now_ms(), 0.0, None)),
        "missing" => f.stand.quota_feed(|| None),
        "passed_reset" => f.reset_quota(quota(
            ACCOUNT,
            "go",
            now_ms(),
            80.0,
            Some(now_ms() / 1000 - 10),
        )),
        "partial" | "ambiguous" | "unavailable" | "month_empty" | "wrong" => {
            let mut feed = quota(ACCOUNT, "go", now_ms(), 80.0, None);
            match case {
                "partial" => {
                    feed["accounts"][0]["windows"].as_array_mut().unwrap().pop();
                }
                "ambiguous" => {
                    let duplicate = feed["accounts"][0].clone();
                    feed["accounts"].as_array_mut().unwrap().push(duplicate);
                }
                "unavailable" => {
                    feed["accounts"][0]["error"] = json!("missing read");
                }
                "month_empty" => {
                    feed["accounts"][0]["windows"][2]["remaining"] = json!(0);
                }
                "wrong" => {
                    feed["accounts"][0]["id"] = json!("different");
                }
                _ => unreachable!(),
            }
            f.reset_quota(feed);
        }
        "login" => {
            let db = rusqlite::Connection::open(f.root.join(".local/share/opencode/opencode.db"))
                .unwrap();
            db.execute(
                "UPDATE credential SET value=?1 WHERE integration_id='opencode-go' AND active=1",
                [json!({"type":"key","key":"synthetic-other"}).to_string()],
            )
            .unwrap();
        }
        "positive" => f.reset_quota(quota(ACCOUNT, "go", now_ms(), 85.0, None)),
        _ => panic!("unexpected fixture case"),
    };
    let mut entering = worker(&f.w, "%5", &["enter", "w6"])
        .env("HOME", &f.root)
        .spawn()
        .unwrap();
    until("outcome", || {
        (f.files.join("status").exists() || f.tree.join(".worker/config").exists()).then_some(())
    });
    let config = fs::read(f.tree.join(".worker/config"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .unwrap_or(Value::Null);
    fs::write(f.root.join("stop-opencode"), "").unwrap();
    let outcome = entering.wait().unwrap();
    let status = fs::read_to_string(f.files.join("status")).unwrap_or_default();
    let held = status.starts_with("not started: ");
    eprintln!(
        "NEXT {case} paid={} free={} held={held}",
        config["model"] == "opencode-go/custom",
        config["model"] == "opencode/custom-free"
    );
    if case == "positive" {
        assert!(outcome.success());
        let notes = comments(&f);
        let body = notes[0]["body"].as_str().unwrap();
        let saved = body
            .split(" at commit ")
            .nth(1)
            .and_then(|r| r.split(';').next())
            .unwrap();
        let present = Command::new("git")
            .arg("-C")
            .arg(&f.tree)
            .args(["show", &format!("{saved}:carry.txt")])
            .output()
            .unwrap()
            .stdout
            == b"resume me";
        let loaded = fs::read(f.tree.join("carry.txt")).is_ok_and(|v| v == b"resume me");
        let in_prompt = fs::read_to_string(f.files.join("prompt.txt"))
            .ok()
            .is_some_and(|t| t.contains(saved) || t.contains("worker/w5-limit-"));
        eprintln!(
            "RESUME commit_reachable={present} loaded_in_new_tree={loaded} prompt_mentions_ref={in_prompt}"
        );
        assert!(present);
        assert_eq!(
            config,
            json!({"model":"opencode-go/custom","small_model":"opencode-go/custom","enabled_providers":["opencode-go"]})
        );
    } else {
        assert!(config.is_null() && held && !outcome.success());
    }
}
#[test]
fn private_next_stale() {
    private_next_entry("stale")
}
#[test]
fn private_next_exhausted() {
    private_next_entry("exhausted")
}
#[test]
fn private_next_missing() {
    private_next_entry("missing")
}
#[test]
fn private_next_changed_login() {
    private_next_entry("login")
}
#[test]
fn private_next_fresh_positive() {
    private_next_entry("positive")
}

#[test]
fn private_next_passed_reset() {
    private_next_entry("passed_reset")
}
#[test]
fn private_next_partial() {
    private_next_entry("partial")
}
#[test]
fn private_next_ambiguous() {
    private_next_entry("ambiguous")
}
#[test]
fn private_next_unavailable() {
    private_next_entry("unavailable")
}
#[test]
fn private_next_month_empty() {
    private_next_entry("month_empty")
}
#[test]
fn private_next_wrong() {
    private_next_entry("wrong")
}
