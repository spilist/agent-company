use super::Workspace;
use serde_json::json;

#[path = "retro/effect.rs"]
mod effect;
#[path = "retro/slice.rs"]
mod slice;
#[path = "retro/support.rs"]
mod support;
use support::{first_retro, follow_up, next_retro, retro_body, review};

#[test]
fn the_controller_writes_a_grounded_retro_at_the_top_once_per_period() {
    let mut w = Workspace::new();
    let view = w.show();
    assert_eq!(view["retro"]["time_kst"], json!("09:00"));
    assert_eq!(view["retro"]["period_hours"], json!(24));

    // Only the commander may move the schedule; out-of-range values are refused too.
    for (key, actor, hour, period) in [
        ("not-commander", "worker-a", 8, 24),
        ("range", "commander", 24, 24),
        ("period-range", "commander", 9, 0),
    ] {
        let moved = json!({"operation":"retro","hour":hour,"minute":0,"period_hours":period,"reason":"Fixture"});
        w.reject(key, actor, moved);
    }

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
    let old = "UPDATE workspace_comments SET recorded_at='2020-01-01T00:00:00Z' WHERE id IN ('old','early','late')";
    let thread = first_retro(&mut w, old);

    let view = w.show();
    let latest = view["retro"]["latest"].clone();
    assert_eq!(view["retro"]["time_kst"], json!("00:00"));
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

    let other = view["boards"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["key"] == "other")
        .unwrap();
    assert_eq!(other["threads"][0], thread.as_str());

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
    w.apply("approve-trial","commander",json!({"operation":"assess","task":task,"expected":w.basis_for(&task),"report":"ws-comparison-result","verdict":"accept","summary":"Baseline recorded","evidence":[{"reference":"run","observation":"Counterexample: missing baseline.\nRuled out by both timings."}]}));
    w.apply("premature-effect","commander",json!({"operation":"comment","thread":task,"body":format!("ac:effect:improved {task} 9/12->1/10 looked fine right away")}));
    // A question asked on a retro outlives later retros and reaches the phone once.
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices.execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','overlord','https://push.example.test/sub',1,1);").unwrap();
    drop(devices);
    let asked = w.apply("follow-up","commander",json!({"operation":"question","thread":thread,"basis":super::delegation::basis(&w,&thread),"body":"Keep this schedule?","options":["Keep","Change"],"respondent":"commander","affects":[],"supersedes":null}))["result"].clone();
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
    assert_eq!(view["questions"][0]["current"], true);
    assert_eq!(view["decisions"][0]["question"], "follow-up");
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let pushed = "SELECT count(*) FROM workspace_push_outbox WHERE kind='decision'";
    let pushed: i64 = db.query_row(pushed, [], |row| row.get(0)).unwrap();
    assert_eq!(pushed, 1);

    // An answer too long for a retro is named by that retro alone and stays whole in its
    // conversation, even when an earlier retro names one with the same words.
    let long = format!("Keep{}", "한".repeat(21_844));
    let mut basis = asked["response_basis"].clone();
    for (id, question) in [
        ("confirmed", "follow-up"),
        ("later-answer", "later-question"),
    ] {
        if id == "later-answer" {
            basis = w.apply(question,"commander",json!({"operation":"question","thread":thread,"basis":super::delegation::basis(&w,&thread),"body":"Keep the next one?","options":["Keep","Change"],"respondent":"commander","affects":[],"supersedes":null}))["result"]["response_basis"].clone();
        }
        w.apply(id,"commander",json!({"operation":"answer","thread":thread,"question":question,"basis":basis,"body":long}));
        db.execute(
            "UPDATE workspace_comments SET recorded_at='2001-01-01T00:00:00Z' WHERE id=?1",
            [id],
        )
        .unwrap();
        let body = next_retro(&mut w);
        assert!(
            body.len() <= 10 * 1024 && body.contains("사령관 결정 · 총 1건\n- 1건 생략"),
            "{body}"
        );
        let view = w.show_as("worker-a");
        let comments = view["comments"].as_array().unwrap();
        let post = comments.iter().find(|c| c["body"] == body).unwrap();
        assert!(body.contains(post["id"].as_str().unwrap()));
        assert_eq!(post["retro_omitted"]["answers"], json!([id]));
        assert!(comments.iter().any(|c| c["id"] == id && c["body"] == long));
    }
}
