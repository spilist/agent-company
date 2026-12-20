//! A host's own facts through the real binary: the controller's loop stores them, a restart keeps
//! them with their time, a person's declaration is read and never written, and a peer's survey
//! reaches the team through the operator import without inheriting another host's records.
use super::super::{
    delivery::{Overlord, until},
    success,
};
use super::Workspace;
use serde_json::{Value, json};
use std::{fs, process::Command, time::UNIX_EPOCH};

fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

fn machines(w: &Workspace) -> Vec<Value> {
    w.show()["seat"]["machines"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// `ac worker survey` as an operator runs it on a peer, with that peer's own worker configuration
/// in CONFIG, where its declaration sits beside `agents.json`.
fn survey(w: &Workspace, config: &std::path::Path) -> Value {
    let root = w.directory.path();
    success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "survey"])
            .env(
                "AC_OVERLORD",
                fs::read_to_string(root.join("overlord")).unwrap(),
            )
            .env("AC_WORKER_AGENTS", config.join("agents.json"))
            .output()
            .unwrap(),
    )
}

/// The Contract's operator refresh: keep the map, add the survey under the roster name only when
/// the survey names that host.
fn import(w: &Workspace, name: &str, survey: &Value) {
    let path = w.store.join("worker-peers.json");
    let mut peers: Value =
        fs::read_to_string(&path).map_or(json!({}), |text| serde_json::from_str(&text).unwrap());
    if survey["host"] == name {
        peers[name] = survey.clone();
    }
    fs::write(path, peers.to_string()).unwrap();
}

#[test]
fn machine_facts_survive_restart_reach_the_team_and_pass_nothing_to_a_new_host() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_owned();
    fs::write(root.join("agents.json"), "[]").unwrap();
    // A store copied from another machine, whose reading said portable and declared server.
    fs::create_dir_all(&w.store).unwrap();
    let copied = json!({"observed_at":now(),"mobility":"portable","power":"battery",
        "charging":false,"intent":"applied","server":true});
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"old-host","checked_at":now(),"agents":{},"machine":copied},[]]).to_string(),
    )
    .unwrap();
    let declaration = root.join("machine.json");
    let declared = json!({"host":"fixture","server":true}).to_string();
    fs::write(&declaration, &declared).unwrap();
    let _overlord = Overlord::start(&w, vec![]);
    w.start();

    // The loop's first reading replaces the copied one with this host's own facts.
    let local = until("the local machine facts", || {
        machines(&w)
            .into_iter()
            .find(|m| m["local"] == true && m["host"] == "fixture" && m["facts"].is_object())
    });
    let facts = &local["facts"];
    assert_eq!(facts["intent"], "applied");
    assert_eq!(facts["server"], true);
    assert_eq!(facts["fresh"], true);
    assert!(now() - facts["observed_at"].as_u64().unwrap() < 120_000);
    assert!(machines(&w).iter().all(|m| m["host"] != "old-host"));
    // The service and the operator's survey read the same hardware the same way.
    let own = survey(&w, &root)["machine"].clone();
    for field in ["mobility", "power", "charging", "intent", "server"] {
        assert_eq!(own[field], facts[field], "{field}");
    }
    let stored = fs::read_to_string(w.store.join("worker-local.json")).unwrap();
    assert!(!stored.contains(&root.display().to_string()));

    // A restart without Overlord runs no survey, so the stored reading is all the team sees.
    w.stop();
    fs::remove_file(root.join("overlord")).unwrap();
    w.start();
    let kept = machines(&w)
        .into_iter()
        .find(|m| m["local"] == true)
        .unwrap();
    assert_eq!(kept["facts"], local["facts"]);
    assert_eq!(fs::read_to_string(&declaration).unwrap(), declared);

    // The team reads peers through the operator import: the real survey of one peer, an older
    // peer whose survey has no facts, and a laptop as it reads itself: a server that moves, charging.
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"controller","checked_at":now(),"agents":{}},["fixture","old-peer","laptop"]])
            .to_string(),
    )
    .unwrap();
    fs::write(root.join("overlord"), "").unwrap();
    let peer_config = root.join("peer");
    fs::create_dir_all(&peer_config).unwrap();
    fs::write(peer_config.join("agents.json"), "[]").unwrap();
    fs::write(
        peer_config.join("machine.json"),
        json!({"host":"another-host","server":true}).to_string(),
    )
    .unwrap();
    w.stop();
    let peer = {
        let stand = Overlord::start(&w, vec![]);
        let reading = survey(&w, &peer_config);
        drop(stand);
        reading
    };
    fs::write(root.join("overlord"), "").unwrap();
    w.start();
    import(&w, "fixture", &peer);
    import(
        &w,
        "old-peer",
        &json!({"host":"old-peer","checked_at":now(),"agents":{}}),
    );
    let hour_ago = now() - 3_600_000;
    import(
        &w,
        "laptop",
        &json!({"host":"laptop","checked_at":hour_ago,"agents":{},
        "machine":{"observed_at":hour_ago,"mobility":"portable","power":"ac","charging":true,
            "intent":"applied","server":true}}),
    );
    let team = machines(&w);
    let host = |name: &str| team.iter().find(|m| m["host"] == name).unwrap().clone();
    // A declaration written for another host is shown as ignored and passes nothing on.
    assert_eq!(host("fixture")["facts"]["intent"], "ignored");
    assert_eq!(host("fixture")["facts"]["server"], Value::Null);
    assert_eq!(host("fixture")["facts"]["mobility"], own["mobility"]);
    assert_eq!(host("old-peer")["facts"], Value::Null);
    assert!(host("old-peer")["fresh"] == true);
    // Being a server and charging on AC do not make the laptop stay, and an hour-old reading is stale.
    let laptop = host("laptop")["facts"].clone();
    assert_eq!(
        (
            laptop["mobility"].clone(),
            laptop["server"].clone(),
            laptop["charging"].clone(),
            laptop["fresh"].clone()
        ),
        (json!("portable"), json!(true), json!(true), json!(false))
    );
}

#[test]
fn omitted_workers_are_quiet_and_follow_the_machine_switch() {
    let mut w = Workspace::empty();
    let at = now();
    let quota = json!({"positive":true,"updated_at":at,"reset_at":null});
    w.start();
    fs::write(
        w.store.join("worker-local.json"),
        json!([{"host":"fixture","checked_at":at,"agents":{
            "codex":{"profile":"recognized","observer":true,"configured":true,"off":true,"quota":quota},
            "claude":{"profile":"unverified","observer":false,"configured":false,"off":false,"quota":null},
            "pi":{"profile":"recognized","observer":true,"configured":true,"off":false,"quota":quota}
        }},["peer"]]).to_string(),
    )
    .unwrap();
    fs::write(
        w.store.join("worker-peers.json"),
        json!({"peer":{"host":"peer","checked_at":at,"agents":{
            "codex":{"profile":"recognized","observer":false,"configured":false,"quota":null}
        }}})
        .to_string(),
    )
    .unwrap();
    w.apply("skip","commander",json!({"operation":"seat_loop","enabled":false,"skip":["muse@fixture","opencode@peer"],"reason":"Fixture","expected":0}));
    let machines = w.show()["seat"]["machines"].clone();
    let agent = |host: &str, cli: &str| {
        machines
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["host"] == host)
            .unwrap()["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == cli)
            .unwrap()
            .clone()
    };
    let codex = agent("fixture", "codex");
    assert_eq!(
        (codex["availability"].clone(), codex["off"].clone()),
        (json!("Off"), json!(true))
    );
    assert_eq!(codex["pickup"], "off");
    let claude = agent("fixture", "claude");
    assert_eq!(
        (claude["availability"].clone(), claude["off"].clone()),
        (json!("Login unverified"), json!(false))
    );
    let muse = agent("fixture", "muse");
    assert_eq!(
        (muse["availability"].clone(), muse["skipped"].clone()),
        (json!("Skipped"), json!(true))
    );
    let absent = agent("fixture", "opencode");
    assert_eq!(
        (
            absent["availability"].clone(),
            absent["off"].clone(),
            absent["skipped"].clone()
        ),
        (json!("No reading"), json!(false), json!(false))
    );
    let peer_skipped = agent("peer", "opencode");
    assert_eq!(
        (
            peer_skipped["availability"].clone(),
            peer_skipped["skipped"].clone()
        ),
        (json!("Skipped"), json!(true))
    );
    let peer_absent = agent("peer", "agy");
    assert_eq!(
        (
            peer_absent["availability"].clone(),
            peer_absent["skipped"].clone()
        ),
        (json!("No reading"), json!(false))
    );
    assert_eq!(agent("fixture", "pi")["availability"], "Fit");
    let old = agent("peer", "codex");
    assert_eq!(
        (old["off"].clone(), old["availability"].clone()),
        (
            json!(false),
            json!("Disabled, account mismatch or invalid model")
        )
    );
}
#[test]
fn agy_login_watch_opens_one_decision_per_host_and_closes_only_on_signed_in() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let store = w.store.clone();
    fs::create_dir_all(&store).unwrap();
    fs::write(root.join("login-fast"), "").unwrap();
    let devices = rusqlite::Connection::open(store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL CHECK(route IN ('off','ac','overlord')), endpoint TEXT UNIQUE, decisions INTEGER NOT NULL CHECK(decisions IN (0,1)), comments INTEGER NOT NULL CHECK(comments IN (0,1)), decision_after INTEGER NOT NULL DEFAULT 0, comment_after INTEGER NOT NULL DEFAULT 0, CHECK((route = 'off' AND endpoint IS NULL) OR (route <> 'off' AND endpoint IS NOT NULL)));").unwrap();
    devices.execute("INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES('test_device_123456','overlord','https://push.example.test/phone',1,0)", []).unwrap();
    drop(devices);
    w.start();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let authority = || -> (i64, i64, i64) {
        (
            db.query_row("SELECT COUNT(*) FROM workspace_sessions", [], |r| r.get(0))
                .unwrap(),
            db.query_row("SELECT COUNT(*) FROM workspace_grants", [], |r| r.get(0))
                .unwrap(),
            db.query_row("SELECT COUNT(*) FROM workspace_commissions", [], |r| {
                r.get(0)
            })
            .unwrap(),
        )
    };
    let initial_authority = authority();
    let reading =
        |profile: &str| json!({"profile":profile,"observer":true,"configured":true,"quota":null});
    let local = |profile: &str, checked: u64| {
        fs::write(store.join("worker-local.json"), json!([{"host":"laptop","checked_at":checked,"agents":{"agy":reading(profile)}},["server"]]).to_string()).unwrap()
    };
    let peer = |profile: &str, checked: u64| {
        fs::write(store.join("worker-peers.json"), json!({"server":{"host":"server","checked_at":checked,"agents":{"agy":reading(profile)}}}).to_string()).unwrap()
    };
    let observed = |checked: u64| {
        until("login check committed", || {
            let found: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM workspace_login_checks WHERE checked_at=?1)",
                    [i64::try_from(checked).unwrap()],
                    |row| row.get(0),
                )
                .unwrap();
            found.then_some(())
        })
    };
    let sample = now();
    local("recognized", sample);
    observed(sample);
    w.stop();
    local("login_required", sample - 1);
    w.start();
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert!(w.show()["questions"].as_array().unwrap().is_empty());
    local("login_required", sample + 1);
    peer("login_required", now());
    let open = until("two agy login decisions", || {
        let view = w.show();
        (view["decisions"].as_array()?.len() == 2).then_some(view)
    });
    let questions = open["questions"].as_array().unwrap().clone();
    assert_eq!(questions.len(), 2);
    let mut ids = Vec::new();
    for host in ["laptop", "server"] {
        let q = questions
            .iter()
            .find(|q| {
                q["body"]
                    .as_str()
                    .is_some_and(|b| b.contains(&format!("agy 로그인 필요: {host}")))
            })
            .unwrap();
        assert_eq!(q["state"], "yours");
        assert_eq!(q["respondent"], "commander");
        assert!(
            q["body"]
                .as_str()
                .unwrap()
                .contains("AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 agy login --no-browser")
        );
        let grounds = q["grounds"].as_str().unwrap();
        assert!(grounds.contains("https://overlord.test"));
        assert!(grounds.contains("+ New session") && grounds.contains("New window"));
        assert!(grounds.contains("agy login --status"));
        ids.push(q["id"].as_str().unwrap().to_owned());
    }
    let outbox = || -> i64 {
        db.query_row(
            "SELECT COUNT(*) FROM workspace_push_outbox WHERE kind='decision'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(outbox(), 2);
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert_eq!(w.show()["decisions"].as_array().unwrap().len(), 2);
    assert_eq!(outbox(), 2);
    local("recognized", sample);
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert_eq!(w.show()["decisions"].as_array().unwrap().len(), 2);
    assert_eq!(outbox(), 2);
    local("unverified", now());
    peer("recognized", now() - 3_600_000);
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert_eq!(w.show()["decisions"].as_array().unwrap().len(), 2);
    local("recognized", now());
    let one = until("local decision withdrawn", || {
        let view = w.show();
        (view["decisions"].as_array()?.len() == 1).then_some(view)
    });
    assert_eq!(one["decisions"][0]["question"], ids[1]);
    let state = |id: &str| -> Value {
        let doc: String = db
            .query_row(
                "SELECT document FROM workspace_questions WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str(&doc).unwrap()
    };
    assert_eq!(state(&ids[0])["withdrawal"]["actor"], "controller");
    assert_eq!(
        state(&ids[0])["withdrawal"]["reason"],
        "agy login confirmed by agy login --status"
    );
    peer("recognized", now());
    until("all login decisions withdrawn", || {
        (w.show()["decisions"].as_array()?.is_empty()).then_some(())
    });
    assert_eq!(state(&ids[1])["withdrawal"]["actor"], "controller");
    w.stop();
    w.start();
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert!(w.show()["decisions"].as_array().unwrap().is_empty());
    let ahead = now() + 60_000;
    local("login_required", ahead);
    let reopened = until("second local attempt", || {
        let view = w.show();
        let decisions = view["decisions"].as_array()?.clone();
        (decisions.len() == 1 && decisions[0]["question"] != ids[0]).then_some(view)
    });
    let second = reopened["decisions"][0]["question"].as_str().unwrap();
    assert!(second.ends_with("-2"));
    assert_eq!(outbox(), 3);
    let question = reopened["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == second)
        .unwrap()
        .clone();
    w.apply(
        "answer-login",
        "commander",
        json!({
            "operation":"answer",
            "thread":question["thread"],
            "question":second,
            "basis":question["response_basis"],
            "body":"Not signed in yet"
        }),
    );
    until("answered decision leaves the board", || {
        w.show()["decisions"].as_array()?.is_empty().then_some(())
    });
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert!(w.show()["decisions"].as_array().unwrap().is_empty());
    assert_eq!(outbox(), 3);
    local("recognized", ahead - 1);
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert!(state(second)["withdrawal"].is_null());
    assert!(w.show()["decisions"].as_array().unwrap().is_empty());
    assert_eq!(outbox(), 3);
    local("recognized", ahead + 1_000);
    observed(ahead + 1_000);
    assert!(w.show()["decisions"].as_array().unwrap().is_empty());
    assert_eq!(outbox(), 3);
    assert_eq!(state(second)["withdrawal"]["actor"], "controller");
    local("recognized", ahead + 1_500);
    observed(ahead + 1_500);
    local("login_required", ahead + 1_499);
    std::thread::sleep(std::time::Duration::from_millis(2200));
    assert!(w.show()["decisions"].as_array().unwrap().is_empty());
    assert_eq!(outbox(), 3);
    local("login_required", ahead + 2_000);
    let again = until("fresh missing sample opens attempt 3", || {
        let view = w.show();
        let decisions = view["decisions"].as_array()?.clone();
        (decisions.len() == 1
            && decisions[0]["question"]
                .as_str()
                .is_some_and(|id| id.ends_with("-3")))
        .then_some(view)
    });
    assert_eq!(again["decisions"].as_array().unwrap().len(), 1);
    assert_eq!(outbox(), 4);
    assert_eq!(authority(), initial_authority);
}

#[test]
fn agy_login_decision_keeps_the_operational_main_conversation() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let store = w.store.clone();
    fs::create_dir_all(&store).unwrap();
    fs::write(root.join("login-fast"), "").unwrap();
    let devices = rusqlite::Connection::open(store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL CHECK(route IN ('off','ac','overlord')), endpoint TEXT UNIQUE, decisions INTEGER NOT NULL CHECK(decisions IN (0,1)), comments INTEGER NOT NULL CHECK(comments IN (0,1)), decision_after INTEGER NOT NULL DEFAULT 0, comment_after INTEGER NOT NULL DEFAULT 0, CHECK((route = 'off' AND endpoint IS NULL) OR (route <> 'off' AND endpoint IS NOT NULL)));").unwrap();
    devices.execute("INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES('test_device_123456','overlord','https://push.example.test/phone',1,0)", []).unwrap();
    drop(devices);
    w.start();
    for (id, engine) in [("worker-a", "codex"), ("worker-b", "claude")] {
        w.apply(
            id,
            "commander",
            json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("fixture-{id}"),"label":id}),
        );
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(id)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    super::super::conversation::start(&w);
    w.apply(
        "observe",
        "worker-b",
        json!({"operation":"observe","valid_seconds":1,"unknown_seconds":3,"settle_seconds":4,"readings":[{"subject":"probe","level":"ok","summary":""}]}),
    );
    let operational = w.show()["main_conversation"].as_str().unwrap().to_owned();
    let reading =
        json!({"profile":"login_required","observer":true,"configured":true,"quota":null});
    fs::write(
        store.join("worker-local.json"),
        json!([{"host":"laptop","checked_at":now(),"agents":{"agy":reading}},[]]).to_string(),
    )
    .unwrap();
    let open = until("agy login decision", || {
        let view = w.show();
        (view["decisions"].as_array()?.len() == 1).then_some(view)
    });
    assert_eq!(open["main_conversation"], operational);
    assert_ne!(open["decisions"][0]["thread"], operational);
}

#[test]
fn worker_list_reads_agy_status_without_leaking_token_or_cli_output() {
    use std::os::unix::fs::PermissionsExt;
    let w = Workspace::empty();
    let root = w.directory.path();
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let token = root.join(".gemini/antigravity-cli/antigravity-oauth-token-unified");
    fs::create_dir_all(token.parent().unwrap()).unwrap();
    let secret = "TOKEN_SECRET_SHOULD_NOT_LEAK";
    fs::write(&token, secret).unwrap();
    let script = format!(
        "{}{}",
        "#!",
        "/bin/sh\nif [ -f \"$HOME/signed\" ]; then printf 'Signed in as account-private (Google OAuth).\\n'; exit 0; fi\ncat \"$HOME/.gemini/antigravity-cli/antigravity-oauth-token-unified\" >&2\nexit 1\n"
    );
    fs::write(bin.join("agy"), script).unwrap();
    fs::set_permissions(bin.join("agy"), fs::Permissions::from_mode(0o755)).unwrap();
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["worker", "list"])
            .env_clear()
            .env("HOME", root)
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("AC_WORKER_MODEL_AGY", "gemini-helium-high")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{stderr}");
        assert!(!stdout.contains(secret) && !stderr.contains(secret));
        let rows: Vec<Value> = serde_json::from_str(&stdout).unwrap();
        rows.into_iter().find(|r| r["agent"] == "agy").unwrap()
    };
    let missing = run();
    assert_eq!(missing["recognized"], false);
    assert!(
        missing["problem"]
            .as_str()
            .unwrap()
            .contains("missing or expired")
    );
    fs::write(root.join("signed"), "").unwrap();
    let signed = run();
    assert_eq!(signed["recognized"], true);
    assert_eq!(signed["account"], "google:1a40d318853e04e906f7");
    assert_eq!(signed["problem"], Value::Null);
    assert_eq!(signed["model"], "gemini-helium-high");
}

#[test]
fn server_projects_per_machine_pi_credits_from_surveys() {
    let mut w = Workspace::empty();
    fs::create_dir_all(&w.store).unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    until("the initial local survey", || {
        fs::exists(w.store.join("worker-local.json"))
            .ok()
            .filter(|&found| found)
    });
    let at = now();
    let credit = json!({
        "observed_at": at, "error": null,
        "snapshot": {
            "currency":"USD","balance_micros":12340000,"credit_limit_micros":0,
            "available_balance_micros":12340000,
            "model_credits":[{"remaining_micros":5000000,"expires_at":at + 60000}],
            "key_status":"active","suspension_reason":null,
            "spending_limit":{"enforcement":"hard","daily":null,"weekly":null,"monthly":null,"as_of":at - 1000}
        }
    });
    let survey = |host: &str| {
        json!({"host":host,"checked_at":at,"agents":{"pi":{
            "profile":"recognized","observer":true,"configured":true,"quota":null,
            "route":{"profile":"pi","provider":"opengateway","readable":false,"listed":true},
            "credits":credit
        }}})
    };
    fs::write(
        w.store.join("worker-local.json"),
        json!([survey("local"), ["peer"]]).to_string(),
    )
    .unwrap();
    fs::write(
        w.store.join("worker-peers.json"),
        json!({"peer":survey("peer")}).to_string(),
    )
    .unwrap();
    stand.quotas(json!({"accounts":[],"updated_at":at}));
    let commander = fs::read_to_string(w.credential("commander")).unwrap();
    let mut response = ureq::get(format!("{}/api/quotas", w.endpoint))
        .header("Authorization", format!("Bearer {}", commander.trim()))
        .call()
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let view: Value = response.body_mut().read_json().unwrap();
    let credits = view["credits"].as_array().unwrap();
    assert_eq!(credits.len(), 2);
    assert_eq!(credits[0]["host"], "local");
    assert_eq!(credits[1]["host"], "peer");
    assert_eq!(credits[0]["snapshot"]["balance_micros"], 12340000);
    assert_eq!(credits[1]["snapshot"]["balance_micros"], 12340000);
    assert_eq!(credits[0]["snapshot"]["currency"], "USD");
    assert_eq!(credits[0]["snapshot"]["spending_limit"]["as_of"], at - 1000);
    assert_eq!(credits[0]["observed_at"], at);
    assert!(!view.to_string().contains("private"));
}
