use super::{Workspace, duty::until};
use serde_json::json;

#[path = "retro/omitted.rs"]
mod omitted;
#[path = "retro/slice.rs"]
mod slice;

fn retro_body(view: &serde_json::Value) -> &str {
    let thread = &view["retro"]["latest"]["thread"];
    view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == *thread && c["id"].as_str().unwrap().ends_with("-body"))
        .unwrap()["body"]
        .as_str()
        .unwrap()
}

/// Reports the daily mutation run's test review as its observe request does.
fn review(w: &Workspace, key: &str, valid: u64, summary: &str) {
    w.apply(
        key,
        "worker-a",
        json!({"operation":"observe","valid_seconds":valid,"readings":[
        {"subject":"mutation test review","level":"attention","summary":summary},
        {"subject":"Overlord exchange","level":"unknown","summary":"upstream unavailable"}]}),
    );
}

fn standing_of(w: &Workspace, task: &str) -> String {
    w.show()["goals"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["work"].as_array().unwrap())
        .find(|work| work["task"] == json!(task))
        .map(|work| work["standing"].as_str().unwrap().to_owned())
        .unwrap()
}

fn follow_up(body: &str) -> &str {
    body.split_once("열린 목표").unwrap().0
}

fn next_retro(w: &mut Workspace) -> String {
    let first = w.show()["retro"]["latest"]["id"].clone();
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    // Retro IDs have second precision. Advance past the previous ID before restarting.
    until("the previous ID expires", 5, || {
        db.query_row(
            "SELECT strftime('%s','now') > strftime('%s',max(window_end)) FROM workspace_retros",
            [],
            |row| row.get(0),
        )
        .unwrap()
    });
    db.execute(
        "UPDATE workspace_retros SET window_end = datetime(window_end, '-26 hours')",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until("the retro appears", 90, || {
        w.show()["retro"]["latest"]["id"] != first
    });
    retro_body(&w.show()).to_owned()
}

#[test]
fn the_controller_writes_a_grounded_retro_at_the_top_once_per_period() {
    let mut w = Workspace::new();
    let view = w.show();
    assert_eq!(view["retro"]["time_kst"], json!("09:00"));
    assert_eq!(view["retro"]["period_hours"], json!(24));

    // Only the commander may move the schedule; out-of-range values are refused too.
    w.reject(
        "retro-not-commander",
        "worker-a",
        json!({"operation":"retro","hour":8,"minute":0,"period_hours":24,"reason":"Earlier"}),
    );
    w.reject(
        "retro-range",
        "commander",
        json!({"operation":"retro","hour":24,"minute":0,"period_hours":24,"reason":"Too late"}),
    );
    w.reject(
        "retro-period-range",
        "commander",
        json!({"operation":"retro","hour":9,"minute":0,"period_hours":0,"reason":"Too short"}),
    );

    // The first retro waits for the scheduled KST time after install, so the
    // fixture is installed two days ago and restarted at the due time. Move
    // the schedule to 00:00 KST first so "today's scheduled time" is in the
    // past at any wall clock and the test does not depend on the hour.
    w.apply(
        "retro-early",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Make the first retro due at any wall clock"}),
    );
    super::conversation::start(&w);
    for key in ["manual", "queued", "smooth"] {
        w.apply(key, "commander", json!({"operation":"open","title":key,"body":"Review a change","requirements":"Check publication","session":"worker-a","consumer":"commander"}));
    }
    for (key, task, note) in [
        ("old", "manual", "rebase conflict"),
        ("again", "manual", "rebase repeated on repair"),
        ("early", "manual", "none checked"),
        ("late", "manual", "cache-wait private-sentinel"),
        ("retry", "manual", "cache-wait same repair"),
        ("next", "queued", "cache-wait repeated delay"),
        ("clear", "smooth", "none timed"),
    ] {
        w.apply(key, "worker-a", json!({"operation":"comment","thread":format!("ws-{task}-task"),"body":format!("ac:friction:{note}")}));
    }
    w.stop();
    // A decision device makes the controller capture pushes like the
    // push_events fixture does.
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    drop(devices);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_settings SET value = CAST(strftime('%s','now','-2 days') AS INTEGER) WHERE key='retro_install_unix'",
        [],
    )
    .unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at='2020-01-01T00:00:00Z' WHERE id IN ('old','early','late')",
        [],
    )
    .unwrap();
    drop(db);
    w.start();
    until("the retro appears", 90, || {
        !w.show()["retro"]["latest"].is_null()
    });

    let view = w.show();
    let latest = view["retro"]["latest"].clone();
    let thread = latest["thread"].as_str().unwrap().to_owned();
    let body = retro_body(&view);
    for section in [
        "끝난 일",
        "막힌 일",
        "사령관 결정",
        "열린 약속",
        "레거시에서 옮긴 것",
        "직접 연결된 과제 미확인",
        "해당 기록 없음",
        "이관 원장이 없어 확인할 수 없습니다",
        "열린 목표",
    ] {
        assert!(body.contains(section), "{body}");
    }
    assert!(
        body.contains("cache-wait · 누적 2건 · ws-manual-task/late, ws-queued-task/next"),
        "{body}"
    );
    assert!(
        body.contains("마찰 없음 · 누적 1건 · ws-smooth-task/clear"),
        "{body}"
    );
    assert!(!body.contains("rebase"), "{body}");
    assert!(!body.contains("private-sentinel"), "{body}");
    // No daily mutation run reported a test review or an exchange, so each says it was not observed.
    assert!(
        body.contains(
            "일일 테스트 검토\n- 관측되지 않았습니다\nOverlord 양방향 점검\n- 관측되지 않았습니다\n"
        ),
        "{body}"
    );
    assert_eq!(view["questions"], json!([]));
    assert_eq!(view["decisions"], json!([]));
    assert_eq!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["thread"] == thread)
            .count(),
        1
    );
    assert!(body.contains(latest["next_proposal"].as_str().unwrap()));

    std::thread::sleep(std::time::Duration::from_secs(6));
    let view = w.show();
    assert_eq!(view["retro"]["latest"]["id"], latest["id"]);
    let other = view["boards"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["key"] == "other")
        .unwrap();
    assert_eq!(other["threads"][0], thread.as_str());

    // Main can follow the same cause through an owner and a comparable run.
    let change =
        "cache-wait · owner worker-a · move seed off Verify · baseline 68s · check ws-smooth-task";
    let outcome = "cache-wait · ws-smooth-task/clear · seed started after Verify · 68s to 0s";
    for (key, note) in [("owner", change), ("result", outcome)] {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"comment","thread":thread,"body":note}),
        );
    }
    let view = w.show();
    let replies: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == thread && c["actor"] == "worker-a")
        .map(|c| c["body"].as_str().unwrap())
        .collect();
    assert_eq!(replies, [change, outcome]);

    // A schedule update before the period ends must not post twice.
    w.apply(
        "retro-schedule",
        "commander",
        json!({"operation":"retro","hour":0,"minute":0,"period_hours":24,"reason":"Test the noon board"}),
    );
    let view = w.show();
    assert_eq!(view["retro"]["time_kst"], json!("00:00"));
    assert_eq!(view["retro"]["latest"]["id"], latest["id"]);

    let mission = &view["journal"]["missions"][0]["id"];
    let linked = |key: &str| {
        w.apply(key,"commander",json!({"operation":"work","thread":thread,"basis":super::delegation::basis(&w,&thread),"mission":mission,"mission_revision":1,"title":key,"requirements":"Compare the next run","consumer":"commander","session":"worker-a"}))["result"]["object"].as_str().unwrap().to_owned()
    };
    let task = linked("experiment");
    let open = linked("ongoing");
    let deliver = |w: &Workspace, key: &str| {
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        w.apply(&format!("{key}-result"),"worker-a",json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":format!("ws-{key}"),"summary":"Measured","evidence":[{"reference":"run","observation":"Timing recorded"}]}));
    };
    deliver(&w, "trial");
    w.apply("retry-trial","commander",json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":"ws-trial-result","verdict":"reject","summary":"Missing baseline","evidence":[{"reference":"run","observation":"Only one sample"}]}));

    // Straddle the body within one second, then record a cause during a delayed tick's gap.
    for (key, task, note) in [
        ("same-second", "queued", "rebase new conflict"),
        ("gap", "smooth", "delay measured"),
        ("repair", "manual", "cache-wait repeated"),
    ] {
        w.apply(key, "worker-a", json!({"operation":"comment","thread":format!("ws-{task}-task"),"body":format!("ac:friction:{note}")}));
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-26 hours')
         WHERE id IN ('next','same-second',?1)",
        [format!("{}-body", latest["id"].as_str().unwrap())],
    ).unwrap();
    db.execute(
        "UPDATE workspace_comments SET recorded_at = strftime('%Y-%m-%dT%H:%M:%fZ','now','-25 hours') WHERE id='gap'",
        [],
    )
    .unwrap();
    drop(db);
    // A reported test review is repeated as read, not as "not observed".
    let reviewed = "Test review: 1 test file changed since the reviewed commit";
    review(&w, "review-read", 86400, reviewed);
    let second = next_retro(&mut w);
    assert!(
        second.contains("마지막 보고 ws-trial-result (worker-a) · 반려 ws-retry-trial"),
        "{second}"
    );
    assert!(!follow_up(&second).contains("ws-smooth-task"));
    let assigned = |body: &str, owner: &str| {
        body.lines().any(|row| {
            row.contains(&open) && row.contains(&format!("담당 {owner} · 비교 요청 commander"))
        })
    };
    assert!(assigned(&second, "worker-a"), "{second}");
    let route = super::conversation::thread(&w, &open);
    w.apply("reroute","commander",json!({"operation":"assign","thread":open,"generation":route["generation"],"expected":route["basis"]["task"]["expected"],"session":"worker-b","reason":"Transfer comparison"}));
    deliver(&w, "comparison");
    assert!(second.contains("- attention ("), "{second}");
    assert!(
        second.contains("Overlord 양방향 점검\n- unknown (")
            && second.contains("upstream unavailable"),
        "{second}"
    );
    assert!(second.contains(reviewed), "{second}");
    assert!(
        second.contains("rebase · 누적 2건 · ws-manual-task/old, ws-queued-task/same-second"),
        "{second}"
    );
    assert!(second.contains("ws-smooth-task/gap"), "{second}");
    assert!(
        !second.contains("cache-wait") && !second.contains("마찰 없음"),
        "{second}"
    );
    w.apply("again-gap","worker-a",json!({"operation":"comment","thread":"ws-smooth-task","body":"ac:friction:delay on repair"}));
    // A daily reading left unrefreshed past its validity reads expired rather than current.
    let expired = "Test review: reading left to expire";
    review(&w, "review-expired", 86400, expired);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_readings SET observed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-2 days') WHERE subject='mutation test review'",
        [],
    )
    .unwrap();
    drop(db);
    let third = next_retro(&mut w);
    assert!(!third.contains("누적"), "{third}");
    assert!(third.contains("만료된 읽기 ("), "{third}");
    assert!(third.contains(expired), "{third}");
    assert!(
        third.contains("마지막 보고 ws-comparison-result") && !third.contains("반려"),
        "{third}"
    );
    w.apply("early-effect","commander",json!({"operation":"comment","thread":task,"body":format!("ac:effect:improved {task} claimed before the measure was accepted")}));
    w.apply("approve-trial","commander",json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":"ws-comparison-result","verdict":"accept","summary":"Baseline recorded","evidence":[{"reference":"run","observation":"Counterexample: missing baseline.\nRuled out by both timings."}]}));
    assert!(
        standing_of(&w, &task).ends_with("효과 미확인"),
        "{}",
        standing_of(&w, &task)
    );
    let snapshot = w.show();
    let thread = snapshot["retro"]["latest"]["thread"].as_str().unwrap();
    let revised = w.apply("follow-up","commander",json!({"operation":"question","thread":thread,"basis":super::delegation::basis(&w,thread),"body":"Keep this schedule?","options":["Keep","Change"],"respondent":"commander","affects":[],"supersedes":null}));
    assert_eq!(revised["result"]["supersedes"], json!(null));
    let path = w.store.join("journal.sqlite3");
    let counts = || {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.query_row(
            "SELECT count(*) FROM workspace_push_outbox WHERE kind='decision'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(counts(), 1);
    w.apply("premature-effect","commander",json!({"operation":"comment","thread":task,"body":format!("ac:effect:improved {task} looked fine right away")}));
    let fourth = next_retro(&mut w);
    assert!(
        follow_up(&fourth).contains("과제 수락")
            && fourth.contains("수락 ws-approve-trial")
            && fourth.contains("효과 미확인"),
        "{fourth}"
    );
    let fifth = next_retro(&mut w);
    let follow = follow_up(&fifth);
    assert!(
        follow.matches(&task).count() == 1
            && follow.contains("과제 수락 · 비교 기회 없음")
            && follow.matches(&open).count() == 1
            && assigned(follow, "worker-b"),
        "{fifth}"
    );
    let view = w.show();
    assert_eq!(view["questions"].as_array().unwrap().len(), 1);
    assert_eq!(view["questions"][0]["id"], "follow-up");
    assert_eq!(view["questions"][0]["current"], true);
    assert_eq!(view["decisions"][0]["question"], "follow-up");
    assert_eq!(counts(), 1);
    let original = format!("Keep{}", "한".repeat(21_844));
    w.reject("over-limit","commander",json!({"operation":"answer","thread":thread,"question":"follow-up","basis":revised["result"]["response_basis"],"body":format!("{original}x")}));
    w.apply("confirmed","commander",json!({"operation":"answer","thread":thread,"question":"follow-up","basis":revised["result"]["response_basis"],"body":original}));
    assert_eq!(w.show()["decisions"], json!([]));

    let prior = next_retro(&mut w);
    assert!(prior.contains("1건 생략"));
    let ask = w.apply("later-question","commander",json!({"operation":"question","thread":thread,"basis":super::delegation::basis(&w,thread),"body":"Keep the next schedule?","options":["Keep","Change"],"respondent":"commander","affects":[],"supersedes":null}));
    w.apply("later-answer","commander",json!({"operation":"answer","thread":thread,"question":"later-question","basis":ask["result"]["response_basis"],"body":original}));
    rusqlite::Connection::open(&path).unwrap().execute(
        "UPDATE workspace_comments SET recorded_at='2001-01-01T00:00:00Z' WHERE id IN ('confirmed','later-answer')", []).unwrap();
    let catchup = next_retro(&mut w);
    assert!(catchup.len() <= 10 * 1024);
    assert!(catchup.contains("사령관 결정 · 총 1건\n- 1건 생략"));
    assert!(catchup.contains("ac workspace show") && catchup.contains("questions[].answer"));
    let view = w.show_as("worker-a");
    let post = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["body"] == catchup)
        .unwrap();
    assert!(catchup.contains(post["id"].as_str().unwrap()));
    let ids = post["retro_omitted"]["answers"].as_array().unwrap();
    assert_eq!(ids.len(), 1);
    let id = &ids[0];
    assert!(
        view["questions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| q["answer"] == *id)
    );
    let answer = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|comment| comment["id"] == *id)
        .unwrap();
    assert_eq!(answer["body"], original);
    assert_eq!(answer["id"], "later-answer");
    assert_eq!(answer["recorded_at"], "2001-01-01T00:00:00Z");
    assert!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body"] == prior && c["retro_omitted"]["answers"] == json!(["confirmed"]))
    );
    let effect = |w: &Workspace, key: &str, kind: &str| {
        w.apply(key,"commander",json!({"operation":"comment","thread":thread,"body":format!("ac:effect:{kind} {task} timing compared")}));
    };
    effect(&w, "effect-recurred", "recurred");
    let sixth = next_retro(&mut w);
    assert!(
        follow_up(&sixth)
            .lines()
            .any(|row| row.contains(&task) && row.contains("재발")),
        "{sixth}"
    );
    effect(&w, "effect-not-yet", "not-yet");
    let seventh = next_retro(&mut w);
    assert!(
        follow_up(&seventh)
            .lines()
            .any(|row| row.contains(&task) && row.contains("비교 기회 없음")),
        "{seventh}"
    );
    w.apply("self-certified","worker-a",json!({"operation":"comment","thread":thread,"body":format!("ac:effect:stopped {task} done by me")}));
    let spoofed = next_retro(&mut w);
    assert!(
        follow_up(&spoofed)
            .lines()
            .any(|row| row.contains(&task) && row.contains("비교 기회 없음")),
        "{spoofed}"
    );
    effect(&w, "effect-improved", "improved");
    let standing = |w: &Workspace| standing_of(w, &task);
    assert!(
        standing(&w).starts_with("Complete · 효과 확인 · 근거 timing compared (commander)"),
        "{}",
        standing(&w)
    );
    let accepted_at = w.show()["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == json!(task))
        .unwrap()["assessments"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["recorded_at"]
        .as_str()
        .unwrap()
        .to_owned();
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let original: Vec<(String, String)> = db
        .prepare("SELECT id, created_at FROM workspace_retros")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    db.execute(
        "UPDATE workspace_retros SET created_at=?1 WHERE created_at>?1",
        [&accepted_at],
    )
    .unwrap();
    drop(db);
    w.start();
    let tied = standing(&w);
    assert!(
        tied.contains("비교 기회 없음") && !tied.contains("효과 확인"),
        "{tied}"
    );
    w.stop();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    for (id, at) in &original {
        db.execute(
            "UPDATE workspace_retros SET created_at=?2 WHERE id=?1",
            [id, at],
        )
        .unwrap();
    }
    drop(db);
    w.start();
    assert!(standing(&w).contains("효과 확인"), "{}", standing(&w));
    let eighth = next_retro(&mut w);
    assert!(!follow_up(&eighth).contains(&task), "{eighth}");
    assert_eq!(follow_up(&eighth).matches(&open).count(), 1, "{eighth}");
    effect(&w, "effect-later", "not-yet");
    w.apply("correct-improved","commander",json!({"operation":"amend","thread":thread,"comment":"effect-improved","body":format!("ac:effect:recurred {task} the delay came back")}));
    let corrected = standing(&w);
    assert!(
        corrected.contains("재발 · 근거 the delay came back (commander)"),
        "{corrected}"
    );
    let ninth = next_retro(&mut w);
    assert!(
        follow_up(&ninth).lines().any(|row| row.contains(&task)
            && row.contains("재발 · 근거 the delay came back (commander)")),
        "{ninth}"
    );
    effect(&w, "effect-stopped", "stopped");
    assert!(
        standing(&w).contains("추적 중단") && !standing(&w).contains("효과 확인"),
        "{}",
        standing(&w)
    );
    let tenth = next_retro(&mut w);
    assert!(!follow_up(&tenth).contains(&task), "{tenth}");
    assert_eq!(follow_up(&tenth).matches(&open).count(), 1, "{tenth}");
}
