use super::receipt_fact_selected_ids;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

struct Attempt<'a> {
    id: &'a str,
    thread: &'a str,
    comment: &'a str,
    session: &'a str,
    generation: i64,
    seen: bool,
    hook: bool,
    identity_wrong: bool,
}

struct Fixture {
    db: Connection,
    cases: u64,
    ack_sequence: i64,
    ignored_tenure_sequence: i64,
    receiver_ack_sequence: i64,
    question_sequence: i64,
}

impl Fixture {
    fn new() -> Self {
        let mut db = Connection::open_in_memory().unwrap();
        let transaction = crate::journal::store::begin(&mut db).unwrap();
        transaction.commit().unwrap();
        db.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;
            CREATE TEMP TABLE live_installs(id TEXT PRIMARY KEY) WITHOUT ROWID;
            CREATE TEMP TABLE live_premortems(id TEXT PRIMARY KEY) WITHOUT ROWID;
            CREATE TEMP TABLE live_assessments(id TEXT PRIMARY KEY) WITHOUT ROWID;
            INSERT INTO missions(id,document) VALUES ('m-fact','{}');
            INSERT INTO workspace_sessions(id,document) VALUES
                ('old1','{"engine":"fixture","provider_session":"p-old1"}'),
                ('old2','{"engine":"fixture","provider_session":"p-old2"}'),
                ('cur','{"engine":"fixture","provider_session":"p-cur"}'),
                ('worker','{"engine":"fixture","provider_session":"p-worker"}');
            INSERT INTO workspace_commissions(id,role,document,generation,session,revoked_at,revocation_reason) VALUES
                ('m-old1','main','{}',1,'old1','then','rotated'),
                ('m-old2','main','{}',1,'old2','then','rotated'),
                ('m-worker','main','{}',1,'worker','then','rotated'),
                ('m-cur','main','{}',1,'cur',NULL,NULL);
            "#,
        )
        .unwrap();
        let request = |operation: &str, session: Option<&str>| {
            let mut command = json!({"operation": operation});
            if let Some(session) = session {
                command["session"] = json!(session);
            }
            json!({"actor":"commander","command":command}).to_string()
        };
        for (sequence, key, operation, session) in [
            (1_i64, "bind-old1", "bind", Some("old1")),
            (1_000_000, "revoke-old1", "revoke_commission", None),
            (2_000_000, "bind-old2", "bind", Some("old2")),
            (3_000_000, "revoke-old2", "revoke_commission", None),
            (4_000_000, "bind-worker", "bind", Some("worker")),
            (5_000_000, "revoke-worker", "revoke_commission", None),
            (6_000_000, "bind-cur", "bind", Some("cur")),
        ] {
            db.execute(
                "INSERT INTO workspace_requests(sequence,key,request,receipt) VALUES (?1,?2,?3,'{}')",
                params![sequence, key, request(operation, session)],
            )
            .unwrap();
        }
        Self {
            db,
            cases: 0,
            ack_sequence: 10,
            ignored_tenure_sequence: 1_500_000,
            receiver_ack_sequence: 4_500_000,
            question_sequence: 7_000_000,
        }
    }

    fn request(&self, sequence: i64, key: &str, actor: &str, command: Value) {
        let request = json!({"actor": actor, "command": command}).to_string();
        self.db
            .execute(
                "INSERT INTO workspace_requests(sequence,key,request,receipt) VALUES (?1,?2,?3,'{}')",
                params![sequence, key, request],
            )
            .unwrap();
    }

    fn acknowledge_row(&self, session: &str, comment: &str) {
        self.db
            .execute(
                "INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES (?1,?2,'then',0)",
                params![session, comment],
            )
            .unwrap();
    }

    fn delivery(&self, attempt: Attempt<'_>) {
        let Attempt {
            id,
            thread,
            comment,
            session,
            generation,
            seen,
            hook,
            identity_wrong,
        } = attempt;
        let mut document = json!({
            "id": if identity_wrong { format!("wrong-{id}") } else { id.to_owned() },
            "thread": thread,
            "session": session,
            "generation": generation,
            "provider_session": format!("p-{session}"),
            "messages": [{"id": comment, "digest": "d"}],
        });
        if hook {
            document["hook"] = json!(true);
            document["log"] = json!(1);
        } else if seen {
            document["log"] = json!(1);
        }
        self.db
            .execute(
                "INSERT INTO workspace_deliveries(id,thread,session,generation,document,sent_at,seen_at) VALUES (?1,?2,?3,?4,?5,'then',?6)",
                params![
                    id,
                    thread,
                    session,
                    generation,
                    document.to_string(),
                    seen.then_some("then")
                ],
            )
            .unwrap();
    }

    fn case(&mut self, follows_main: bool, rows: &[&str]) -> (bool, Vec<String>, Option<String>) {
        let index = self.cases;
        self.cases += 1;
        let thread = format!("t-{index}");
        let comment = format!("c-{index}");
        let generation = if follows_main { 6 } else { 1 };
        self.db
            .execute(
                "INSERT INTO tasks(id,mission,document) VALUES (?1,'m-fact','{}')",
                params![thread],
            )
            .unwrap();
        self.db
            .execute(
                "UPDATE workspace_threads SET session=?2,route_role=?3,generation=?4 WHERE id=?1",
                params![thread, "worker", follows_main.then_some("main"), generation],
            )
            .unwrap();
        let source = if follows_main {
            "{}"
        } else {
            r#"{"kind":"answer"}"#
        };
        self.db
            .execute(
                "INSERT INTO workspace_comments(sequence,id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,?3,'commander','receipt fact','then',?4,'d')",
                params![index as i64 + 1, comment, thread, source],
            )
            .unwrap();
        let question = format!("q-{index}");
        self.db
            .execute(
                "INSERT INTO workspace_questions(sequence,id,thread,document) VALUES (?1,?2,?3,?4)",
                params![
                    index as i64 + 1,
                    question,
                    thread,
                    json!({"actor":"cur"}).to_string()
                ],
            )
            .unwrap();
        self.request(
            self.question_sequence,
            &question,
            "cur",
            json!({"operation":"question","thread":thread}),
        );
        self.question_sequence += 1;
        self.db
            .execute(
                "INSERT INTO workspace_answers(id,question) VALUES (?1,?2)",
                params![comment, question],
            )
            .unwrap();
        for (position, kind) in rows.iter().enumerate() {
            let delivery_id = format!("d-{index}-{position}");
            match *kind {
                "acknowledged" => {
                    self.acknowledge_row("old1", &comment);
                    self.request(
                        self.ack_sequence,
                        &format!("ack-{index}-{position}"),
                        "old1",
                        json!({"operation":"acknowledge","thread":thread,"comment":comment,"digest":"d"}),
                    );
                    self.ack_sequence += 1;
                }
                "hook" => {
                    self.acknowledge_row("old1", &comment);
                    self.delivery(Attempt {
                        id: &delivery_id,
                        thread: &thread,
                        comment: &comment,
                        session: "old1",
                        generation,
                        seen: false,
                        hook: true,
                        identity_wrong: false,
                    });
                }
                "seen" => {
                    self.acknowledge_row("old1", &comment);
                    self.delivery(Attempt {
                        id: &delivery_id,
                        thread: &thread,
                        comment: &comment,
                        session: "old1",
                        generation,
                        seen: true,
                        hook: false,
                        identity_wrong: false,
                    });
                }
                "sent" => {
                    self.acknowledge_row("old2", &comment);
                    let sent_generation = if follows_main { 2 } else { 1 };
                    self.delivery(Attempt {
                        id: &delivery_id,
                        thread: &thread,
                        comment: &comment,
                        session: "old2",
                        generation: sent_generation,
                        seen: false,
                        hook: false,
                        identity_wrong: false,
                    });
                }
                "ignored_digest" => {
                    self.acknowledge_row("old1", &comment);
                    self.request(
                        self.ack_sequence,
                        &format!("ignored-digest-{index}-{position}"),
                        "old1",
                        json!({"operation":"acknowledge","thread":thread,"comment":comment,"digest":"other"}),
                    );
                    self.ack_sequence += 1;
                }
                "ignored_identity" => {
                    self.acknowledge_row("old1", &comment);
                    self.delivery(Attempt {
                        id: &delivery_id,
                        thread: &thread,
                        comment: &comment,
                        session: "old1",
                        generation,
                        seen: true,
                        hook: false,
                        identity_wrong: true,
                    });
                }
                "ignored_tenure" => {
                    self.acknowledge_row("old1", &comment);
                    self.request(
                        self.ignored_tenure_sequence,
                        &format!("ignored-tenure-{index}-{position}"),
                        "old1",
                        json!({"operation":"acknowledge","thread":thread,"comment":comment,"digest":"d"}),
                    );
                    self.ignored_tenure_sequence += 1;
                }
                "receiver_ack" => {
                    self.acknowledge_row("worker", &comment);
                    self.request(
                        self.receiver_ack_sequence,
                        &format!("receiver-ack-{index}-{position}"),
                        "worker",
                        json!({"operation":"acknowledge","thread":thread,"comment":comment,"digest":"d"}),
                    );
                    self.receiver_ack_sequence += 1;
                }
                other => panic!("unknown stored receipt kind {other}"),
            }
        }
        let selected = receipt_fact_selected_ids(&self.db, &thread, "cur").unwrap();
        assert!(
            selected.is_empty() || selected == [comment.clone()],
            "{selected:?}"
        );
        let evidence: Option<String> = self
            .db
            .query_row(
                "SELECT evidence FROM prior_main WHERE comment=?1",
                [&comment],
                |row| row.get(0),
            )
            .optional()
            .unwrap();
        if rows.len() == 1 {
            let kind = rows[0];
            let expected = match kind {
                "ignored_digest" | "ignored_identity" | "ignored_tenure" => None,
                "receiver_ack" => (!follows_main).then_some("acknowledged"),
                other => Some(other),
            };
            assert_eq!(
                evidence.as_deref(),
                expected,
                "stored row {kind} was classified as {evidence:?}"
            );
        }
        (selected.is_empty(), selected, evidence)
    }
}

#[test]
fn stored_receipt_evidence_matches_production_delivery_sql_on_every_sample() {
    let output: Value = crate::test_lean::evaluate_args("journal", &["receipt-cases"], &());
    let modules = output.as_array().unwrap();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0][0], "receipt::receipt_evidence");
    let rows = modules[0][1].as_array().unwrap();
    assert_eq!(rows.len(), 274);
    let mut fixture = Fixture::new();
    for row in rows {
        let follows_main = row[0].as_bool().unwrap();
        let kinds: Vec<&str> = row[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|kind| kind.as_str().unwrap())
            .collect();
        let expected = row[2].as_bool().unwrap();
        let (suppressed, selected, _) = fixture.case(follows_main, &kinds);
        assert_eq!(
            suppressed, expected,
            "receipt_evidence for follows_main={follows_main}, rows={kinds:?}, selected={selected:?}"
        );
    }
}
