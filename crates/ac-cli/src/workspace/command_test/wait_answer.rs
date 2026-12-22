use super::*;
use std::time::Duration;

/// The statistics the company index reads, from the stats view of the state.
fn week(w: &Workspace) -> Value {
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let mut response = ureq::get(format!("{}/api/state", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("ac-view", "stats")
        .call()
        .unwrap();
    let answer: Value = response.body_mut().read_json().unwrap();
    answer["stats"]["week"].clone()
}

/// Moves each record to `base` plus its offset in seconds, so only the times differ from
/// what the requests recorded.
fn place(w: &Workspace, base: &str, times: &[(&str, &str, i64)]) {
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    // One whole second for every record, so no offset gains a fraction from the clock.
    let base: String = db
        .query_row(&format!("SELECT strftime('%s',{base})"), [], |row| {
            row.get(0)
        })
        .unwrap();
    for &(kind, id, offset) in times {
        let at = format!("strftime('%Y-%m-%dT%H:%M:%fZ',{base},'unixepoch','{offset} seconds')");
        let statement = match kind {
            "receipt" => format!(
                "UPDATE journal SET receipt=json_set(receipt,'$.recorded_at',{at}) WHERE key='ws-{id}'"
            ),
            "comment" => format!("UPDATE workspace_comments SET recorded_at={at} WHERE id='{id}'"),
            "asked" => format!(
                "UPDATE workspace_questions SET document=json_set(document,'$.recorded_at',{at}) WHERE id='{id}'"
            ),
            _ => format!(
                "UPDATE workspace_questions SET document=json_set(document,'$.recognition.recorded_at',{at}) WHERE id='{id}'"
            ),
        };
        assert_eq!(db.execute(&statement, []).unwrap(), 1, "{statement}");
    }
}

fn wait(week: &Value, report: &str) -> Value {
    (week["waits"].as_array().unwrap().iter())
        .find(|wait| wait["report"] == format!("ws-{report}"))
        .unwrap_or_else(|| panic!("{report} in {week}"))
        .clone()
}

#[test]
fn a_recognized_answer_holds_the_commander_until_its_recognition() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let expected = || thread(&w, &task)["basis"]["task"]["expected"].clone();
    let take = |key: &str| {
        let ready = format!("ready-{key}");
        if thread(&w, &task)["basis"]["task"]["expected"]["generation"] != 0 {
            w.apply(&ready, "worker-a", json!({"operation":"revise","task":task,"expected":expected(),"title":"Repair the observed journey","requirements":"Retain the failure control and verify the consumer path.","consumer":"worker-b","reason":"The answer is recorded."}));
        }
        w.apply(
            key,
            "worker-a",
            json!({"operation":"take","task":task,"expected":expected()}),
        )["result"]["key"]
            .clone()
    };
    let stop = |key: &str, sortie: Value| {
        w.apply(key, "worker-a", json!({"operation":"wait","task":task,"expected":expected(),"sortie":sortie,"reason":"Needs the commander's choice.","resume_when":"The choice is recorded.","uncertain":false}));
    };
    let sortie = take("take-1");
    stop("wait-1", sortie);
    w.apply("ask-1", "worker-a", question(&w, &task, "commander"));
    w.apply(
        "pick",
        "commander",
        json!({"operation":"comment","thread":task,"body":"Installation"}),
    );
    // Before recognition the comment answers nothing: the whole wait stays the commander's.
    let before = "'now','-600 seconds'";
    place(
        &w,
        before,
        &[
            ("receipt", "take-1", -60),
            ("receipt", "wait-1", 0),
            ("asked", "ask-1", 0),
            ("comment", "pick", 60),
        ],
    );
    let open = wait(&week(&w), "wait-1");
    assert_eq!(open["end"], "open");
    assert!(open["seconds"].as_u64().unwrap() >= 599, "{open}");
    assert_eq!(open["held"]["commander"], open["seconds"], "{open}");
    let comment = (w.show()["comments"].as_array().unwrap().iter())
        .find(|c| c["id"] == "pick")
        .unwrap()["source"]["snapshot"]
        .clone();
    w.apply("recognize", "worker-a", json!({"operation":"recognize_answer","thread":task,"question":"ask-1","basis":thread(&w,&task)["basis"],"comment":"pick","digest":comment,"choice":"Installation"}));
    let sortie = take("take-2");
    // The respondent answers directly the second time.
    stop("wait-2", sortie);
    let asked = w.apply("ask-2", "worker-a", question(&w, &task, "commander"))["result"].clone();
    w.apply("reply", "commander", json!({"operation":"answer","thread":task,"question":"ask-2","basis":asked["response_basis"],"body":"Whole first use"}));
    take("take-3");
    let base = "'now','-1 hours'";
    place(
        &w,
        base,
        &[
            ("receipt", "take-1", -60),
            ("receipt", "wait-1", 0),
            ("asked", "ask-1", 0),
            ("comment", "pick", 60),
            ("recognized", "ask-1", 300),
            ("receipt", "ready-take-2", 360),
            ("receipt", "take-2", 360),
            ("receipt", "wait-2", 1000),
            ("asked", "ask-2", 1000),
            ("comment", "reply", 1120),
            ("receipt", "ready-take-3", 1200),
            ("receipt", "take-3", 1200),
        ],
    );
    let week = week(&w);
    let fields = |held: Value| {
        ["commander", "main", "released", "unattributed"].map(|k| held[k].as_u64().unwrap())
    };
    assert_eq!(
        fields(wait(&week, "wait-1")["held"].clone()),
        [300, 0, 60, 0],
        "{week}"
    );
    assert_eq!(
        fields(wait(&week, "wait-2")["held"].clone()),
        [120, 0, 80, 0],
        "{week}"
    );
    assert_eq!(fields(week["held"].clone()), [420, 0, 140, 0], "{week}");
}

#[test]
fn an_unchanged_look_is_not_made_again_and_a_change_outside_the_journal_is() {
    let w = super::Workspace::new();
    let key = std::fs::read_to_string(w.credential("commander")).unwrap();
    let look = || {
        std::thread::sleep(std::time::Duration::from_millis(5200));
        let mut response = ureq::get(format!("{}/api/state", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()))
            .header("ac-view", "look")
            .call()
            .unwrap();
        let tag = response.headers()["etag"].to_str().unwrap().to_owned();
        (
            tag,
            response
                .body_mut()
                .read_json::<serde_json::Value>()
                .unwrap(),
        )
    };
    let mut last = look();
    let same = (0..5).any(|_| {
        let next = look();
        let same = next.0 == last.0;
        assert_eq!(
            same,
            next.1["idle_offer"]["observed_at"] == last.1["idle_offer"]["observed_at"],
            "the view is made again exactly when its tag moves"
        );
        last = next;
        same
    });
    assert!(same, "nothing changed, yet the tag moved at every read");
    std::fs::write(
        w.store.join("health.json"),
        r#"{"service loop: x":{"summary":"down","since":"2026-12-19T00:00:00Z"}}"#,
    )
    .unwrap();
    let now = look().1;
    let mut subjects = now["conditions"].as_array().unwrap().iter();
    assert!(subjects.any(|c| c["subject"] == "service loop: x"));
}
