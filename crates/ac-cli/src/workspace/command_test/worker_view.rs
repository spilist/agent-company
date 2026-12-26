use super::*;
use std::process::Command;

fn ask(w: &Workspace, actor: &str, route: &str, tag: &str) -> (u16, String, Value) {
    let mut response = w
        .http
        .get(format!("{}/api/{route}", w.endpoint))
        .header("authorization", w.authorization(actor))
        .header("if-none-match", tag)
        .call()
        .unwrap();
    let tag = response.headers().get("etag");
    let tag = tag.map_or("", |tag| tag.to_str().unwrap()).to_owned();
    let status = response.status().as_u16();
    (
        status,
        tag,
        response.body_mut().read_json().unwrap_or_default(),
    )
}

fn read(w: &Workspace, actor: &str, route: &str) -> (u16, Value) {
    let (status, _, body) = ask(w, actor, route, "none");
    (status, body)
}

const KEYS: [&str; 11] = [
    "actor",
    "conditions",
    "grants",
    "journal",
    "own_report_sequence",
    "questions",
    "schema",
    "seat",
    "sessions",
    "threads",
    "view",
];

#[test]
fn the_worker_read_equals_the_snapshot_and_reads_no_comment_or_audit_trail() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("ask", "worker-a", question(&w, &task, "commander"));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "worker-b-grant",
        "commander",
        json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture execution authority"}),
    );
    w.apply(
        "revoke",
        "commander",
        json!({"operation":"revoke","grant":"worker-b-grant","reason":"The worker session ended"}),
    );
    w.apply(
        "report-reading",
        "worker-a",
        json!({"operation":"observe","valid_seconds":3600,"readings":[{"subject":"Worker w exit blocked","level":"attention","summary":"A reading the supervisors compare"}]}),
    );
    let edit = json!({"operation":"amend","thread":main,"comment":"intent","body":"New scope"});
    w.apply("fix", "commander", edit);
    for actor in ["commander", "worker-a", "worker-b"] {
        let (status, mut full) = read(&w, actor, "state");
        let (narrow_status, narrow) = read(&w, actor, "state?workers=true");
        assert_eq!((status, narrow_status), (200, 200));
        for session in full["sessions"].as_array_mut().unwrap() {
            session.as_object_mut().unwrap().remove("name");
        }
        assert_eq!(narrow["view"], "workers");
        let mut keys: Vec<_> = narrow.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, KEYS, "{actor}");
        for key in [
            "actor",
            "sessions",
            "grants",
            "questions",
            "conditions",
            "own_report_sequence",
            "schema",
        ] {
            assert_eq!(narrow[key], full[key], "{actor} {key}");
        }
        assert!(full["seat"]["automatic_queue"].is_boolean());
        assert_eq!(
            narrow["seat"],
            json!({"automatic_queue": full["seat"]["automatic_queue"]})
        );
        assert!(!full["conditions"].as_array().unwrap().is_empty());
        assert!(!full["questions"].as_array().unwrap().is_empty());
        let revoked = |view: &Value| {
            view["grants"]
                .as_array()
                .unwrap()
                .iter()
                .find(|g| g["id"] == "worker-b-grant")
                .map(|g| g["revoked_at"].is_string())
        };
        assert_eq!(revoked(&narrow), Some(true), "{actor}");
        assert_eq!(narrow["journal"]["tasks"], full["journal"]["tasks"]);
        assert_eq!(narrow["journal"]["missions"], full["journal"]["missions"]);
        let narrow_threads = narrow["threads"].as_array().unwrap();
        for key in [
            "id",
            "target",
            "session",
            "route_role",
            "hold_seconds",
            "generation",
            "revision",
            "basis",
        ] {
            assert!(
                narrow_threads.iter().all(|t| t.get(key).is_some()),
                "{actor} {key}"
            );
        }
        let ids = |threads: &Value| -> Vec<Value> {
            threads
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["id"].clone())
                .collect()
        };
        assert_eq!(
            ids(&narrow["threads"]),
            ids(&full["threads"]),
            "{actor} order"
        );
        for (row, whole) in narrow_threads
            .iter()
            .zip(full["threads"].as_array().unwrap())
        {
            for (key, value) in row.as_object().unwrap() {
                assert_eq!(&whole[key], value, "{actor} thread {} {key}", row["id"]);
            }
        }
    }
    let (_, before) = read(&w, "commander", "state?workers=true");
    let mission = &before["journal"]["missions"][0];
    assert_eq!(mission["revisions"][0]["amended"]["id"], "fix");
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let source = "UPDATE workspace_comments SET source=?1 WHERE id='intent'";
    let kept: String = db
        .query_row(
            "SELECT source FROM workspace_comments WHERE id='intent'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let receipt =
        "UPDATE journal SET receipt=?1 WHERE sequence=(SELECT min(sequence) FROM journal)";
    for (damage, value) in [(source, "{}"), (source, kept.as_str()), (receipt, "{}")] {
        assert_eq!(db.execute(damage, [value]).unwrap(), 1);
        let whole = read(&w, "commander", "state").0;
        assert_eq!(whole == 200, value == kept, "{damage}");
        let (status, view) = read(&w, "commander", "state?workers=true");
        assert_eq!(status, 200, "{damage}");
        assert_eq!(view["journal"], before["journal"]);
    }
}

#[test]
fn a_reader_over_the_bound_can_leave_sections_out_and_the_answer_names_them() {
    let w = Workspace::new();
    w.open();
    let (status, whole) = read(&w, "commander", "state");
    assert_eq!(status, 200);
    assert!(whole.get("omitted").is_none());
    let (status, part) = read(&w, "commander", "state?omit=comments,wiki,nothing");
    assert_eq!(status, 200);
    assert!(part.get("comments").is_none() && part.get("wiki").is_none());
    assert_eq!(part["omitted"], json!(["comments", "wiki"]));
    assert_eq!(part["journal"]["tasks"], whole["journal"]["tasks"]);
    for refused in ["journal", "actor", "schema", "omitted", "Comments", "a.b"] {
        assert_eq!(
            read(&w, "commander", &format!("state?omit={refused}")).0,
            422,
            "{refused}"
        );
    }
    for other in ["workers=true", "seat=true", "task=ws-request-task"] {
        assert_eq!(
            read(&w, "commander", &format!("state?{other}&omit=comments")).0,
            422,
            "{other}"
        );
    }
    let ask = |route: &str, tag: &str| {
        let (status, tag, _) = ask(&w, "commander", route, tag);
        (status, tag)
    };
    let journal = w.hold_revision();
    let (_, whole_tag) = ask("state", "none");
    let (status, omit_tag) = ask("state?omit=comments", &whole_tag);
    assert_eq!(status, 200);
    assert_ne!(whole_tag, omit_tag);
    assert_eq!(ask("state?omit=comments", &omit_tag).0, 304);
    journal.execute_batch("ROLLBACK").unwrap();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show", &w.endpoint])
            .arg(w.credential("commander"))
            .args(args)
            .output()
            .unwrap()
    };
    let out = cli(&["--omit", "comments,wiki"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let printed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed["omitted"], json!(["comments", "wiki"]));
    assert!(!cli(&["--omit", "Comments"]).status.success());
}
