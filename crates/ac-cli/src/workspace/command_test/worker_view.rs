use super::*;

fn read(w: &Workspace, actor: &str, route: &str) -> (u16, Value) {
    let key = fs::read_to_string(w.credential(actor)).unwrap();
    let mut response = w
        .http
        .get(format!("{}/api/{route}", w.endpoint))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("accept-encoding", "identity")
        .call()
        .unwrap();
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_vec().unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

const WORKERS: &str = "state?workers=true";

#[test]
fn supervision_sees_the_same_authority_routing_and_warnings_as_each_reader() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let mut ask = question(&w, &task, "commander");
    let grounds = "z".repeat(4096);
    ask["grounds"] = json!(grounds);
    w.apply("ask", "worker-a", ask);
    w.apply("settled", "worker-a", json!({"operation":"withdraw_question","thread":task,"question":"ask","reason":"Already resolved"}));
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
    fs::create_dir_all(w.store.join("runtime")).unwrap();
    fs::write(
        w.store.join("runtime/upgrade-pending"),
        format!("2026-12-19T00:00:00Z {}", "3".repeat(40)),
    )
    .unwrap();
    let _revision = w.hold_revision();
    let unauthenticated = w
        .http
        .get(format!("{}/api/{WORKERS}", w.endpoint))
        .call()
        .unwrap();
    assert!(unauthenticated.status().is_client_error());
    for actor in ["commander", "worker-a", "worker-b"] {
        let full = w.show_as(actor);
        let (status, view) = read(&w, actor, WORKERS);
        assert_eq!(status, 200);
        assert_eq!(view["view"], "workers");
        for key in [
            "schema",
            "actor",
            "sessions",
            "grants",
            "conditions",
            "own_report_sequence",
        ] {
            assert_eq!(view.get(key), full.get(key), "{actor} {key}");
        }
        assert!(
            view["grants"]
                .as_array()
                .unwrap()
                .iter()
                .any(|g| g["id"] == "worker-b-grant" && g["revoked_at"].is_string())
        );
        assert_eq!(full["questions"][0]["state"], "withdrawn");
        assert_eq!(full["questions"][0]["grounds"], grounds);
        assert!(!view.to_string().contains(&grounds));
        assert!(
            view["conditions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["session"] == "installer")
        );
        let rows = view["threads"].as_array().unwrap();
        let expected = full["threads"].as_array().unwrap();
        assert_eq!(rows.len(), expected.len());
        for (row, old) in rows.iter().zip(expected) {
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
                assert_eq!(row.get(key).unwrap(), &old[key], "{actor} {key}");
            }
        }
        for key in ["questions", "comments", "wiki", "delivery", "main_brief"] {
            assert!(view.get(key).is_none(), "{key}");
        }
        assert!(view["journal"].get("entries").is_none());
    }
}

#[test]
fn the_worker_read_skips_comment_projection_but_keeps_the_current_thread_basis() {
    let w = Workspace::new();
    w.open();
    let full = w.show();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_comments SET source='{}' WHERE id='request'",
        [],
    )
    .unwrap();
    assert_ne!(read(&w, "commander", "state").0, 200);
    let (status, view) = read(&w, "commander", WORKERS);
    assert_eq!(status, 200);
    assert_eq!(view["threads"][0]["basis"], full["threads"][0]["basis"]);
}

#[test]
fn the_worker_read_skips_past_receipts_but_needs_current_gates_and_amendments() {
    let w = Workspace::new();
    w.open();
    let task = "ws-request-task";
    let take = w.apply(
        "pick",
        "worker-a",
        json!({"operation":"take","task":task,"expected":w.basis()}),
    );
    let gate = json!({"status":"pass","observation":"Checked the result"});
    w.apply(
        "finish",
        "worker-a",
        json!({
            "operation":"report","gate":gate, "task":task,"expected":w.basis(),
            "sortie":take["result"]["key"], "summary":"Done.",
            "evidence":[{"reference":"fixture","observation":"Done."}]
        }),
    );
    let before = w.show();
    w.apply(
        "fix",
        "commander",
        json!({
            "operation":"amend","thread":task,"comment":"request","body":"New scope."
        }),
    );
    let full = w.show();
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let damage =
        "UPDATE journal SET receipt='{}' WHERE sequence=(SELECT min(sequence) FROM journal)";
    assert_eq!(db.execute(damage, []).unwrap(), 1);
    assert_ne!(read(&w, "commander", "state").0, 200);
    let (status, view) = read(&w, "commander", WORKERS);
    assert_eq!(status, 200);
    let journal = &view["journal"];
    assert_eq!(
        journal["missions"][0]["revisions"][0]["amended"]["id"],
        "fix"
    );
    assert_eq!(journal["tasks"][0]["reports"][0]["gate"], gate);
    assert_eq!(journal["tasks"], full["journal"]["tasks"]);
    assert_eq!(journal["missions"], full["journal"]["missions"]);
    assert_eq!(view["threads"][0]["basis"], full["threads"][0]["basis"]);
    assert_ne!(
        view["threads"][0]["basis"]["coverage"],
        before["threads"][0]["basis"]["coverage"]
    );
    db.execute_batch(
        "PRAGMA ignore_check_constraints=ON; UPDATE workspace_report_gates SET status='invalid'",
    )
    .unwrap();
    let (status, error) = read(&w, "commander", WORKERS);
    assert_ne!(status, 200);
    assert!(error.to_string().contains("Unknown stored gate status"));
}
