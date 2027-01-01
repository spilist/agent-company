use crate::{
    slots,
    test_child::{in_a_child, repository},
    workspace::{
        credentials,
        store::{self, WorkerRows},
        worker::{holdings, resume},
    },
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

const WAITING: &str = "ws-waiting-task";
const REPORTED: &str = "ws-reported-task";
const RUNNING: &str = "ws-running-task";
const LOST: &str = "ws-lost-task";

struct Fixture<'a> {
    root: &'a Path,
    db: Connection,
}

impl Fixture<'_> {
    fn apply(&self, key: &str, actor: &str, command: Value) {
        let request = json!({"actor":actor,"key":key,"command":command});
        let request = serde_json::from_value(request).unwrap_or_else(|e| panic!("{key}: {e}"));
        store::apply(self.root, &request, "authenticated_workspace")
            .unwrap_or_else(|e| panic!("{key}: {e}"));
    }

    fn basis(&self, thread: &str) -> Value {
        json!(crate::workspace::threads::basis(&self.db, thread).unwrap())
    }

    fn expected(&self, task: &str) -> Value {
        self.basis(task)["task"]["expected"].clone()
    }

    fn take(&self, worker: &str, task: &str) {
        let key = format!("{worker}-take");
        let expected = self.expected(task);
        self.apply(
            &key,
            worker,
            json!({"operation":"take","task":task,"expected":expected}),
        );
    }

    fn sortie(&self, task: &str) -> Value {
        let sql = "SELECT json_extract(document,'$.current_sortie') FROM tasks WHERE id=?1";
        let id: String = self.db.query_row(sql, [task], |r| r.get(0)).unwrap();
        json!(id)
    }

    fn new(root: &Path) -> Fixture<'_> {
        store::initialize(root).unwrap();
        std::fs::write(root.join("report-commit-fixture"), []).unwrap();
        let db = crate::storage::database(&root.join("journal.sqlite3")).unwrap();
        let f = Fixture { root, db };
        for id in ["main-a", "waiter", "reporter", "runner", "holder"] {
            f.apply(id, "commander", json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("p-{id}"),"label":id}));
        }
        for (key, worker) in [
            ("waiting", "waiter"),
            ("reported", "reporter"),
            ("running", "runner"),
            ("lost", "holder"),
        ] {
            f.apply(key, "commander", json!({"operation":"open","title":key,"body":"Do it","requirements":"1. Check it","session":worker,"consumer":"commander"}));
        }
        let digest: String =
            f.db.query_row(
                "SELECT digest FROM workspace_comments WHERE id='waiting'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let source = json!({"session":"ac.workspace","event":"waiting","snapshot":digest});
        f.apply("main", "commander", json!({"operation":"commission","role":"main","sessions":["main-a"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess"],"source":source,"reason":"Fixture"}));
        f.apply("bind", "main-a", json!({"operation":"bind","commission":"main","generation":0,"session":"main-a","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Seen"}]}));
        for (worker, task) in [
            ("waiter", WAITING),
            ("reporter", REPORTED),
            ("runner", RUNNING),
            ("holder", LOST),
        ] {
            f.apply(&format!("{worker}-grant"), "commander", json!({"operation":"grant","session":worker,"scope":{"kind":"target","key":format!("task:{task}")},"capabilities":["work"],"source":source,"reason":"Fixture"}));
            f.take(worker, task);
        }
        credentials::key(root, Some("main-a")).unwrap();
        f.apply("wait", "waiter", json!({"operation":"wait","task":WAITING,"expected":f.expected(WAITING),"sortie":f.sortie(WAITING),"reason":"Need an answer","resume_when":"Main replies","uncertain":false,"commit":"a".repeat(40)}));
        f.apply("report", "reporter", json!({"operation":"report","task":REPORTED,"expected":f.expected(REPORTED),"sortie":f.sortie(REPORTED),"summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Seen"}]}));
        f
    }

    fn answer(&self) {
        self.apply(
            "reply",
            "main-a",
            json!({"operation":"comment","thread":WAITING,"body":"Go on"}),
        );
        self.apply(
            &resume::repair_key(REPORTED, "ws-report"),
            "main-a",
            json!({"operation":"comment","thread":REPORTED,"body":"Repair it"}),
        );
    }

    fn warn(&self) {
        let reading = |subject: &str| json!({"subject":subject,"level":"attention","summary":format!("{subject} claim:root:1.1")});
        for (who, subjects) in [
            (
                "main-a",
                vec![
                    "Worker runner exit blocked",
                    "Worker waiter live agent in slot",
                    "Host a disk",
                ],
            ),
            ("runner", vec!["Worker runner free limit"]),
        ] {
            let readings: Vec<_> = subjects.into_iter().map(reading).collect();
            self.apply(
                &format!("{who}-observe"),
                who,
                json!({"operation":"observe","valid_seconds":3600,"readings":readings}),
            );
        }
    }

    fn rows(&self, rows: &WorkerRows) -> Value {
        store::worker_rows(self.root, "main-a", rows).unwrap()
    }
}

fn list(view: &Value, key: &str) -> Vec<Value> {
    view[key].as_array().unwrap().clone()
}

fn named(rows: &Value, id: &str) -> Value {
    json!(rows.as_array().unwrap().iter().find(|row| row["id"] == id))
}

fn part_of(whole: &Value, rows: &Value) {
    for (whole, rows, part) in [
        (&whole["journal"], &rows["journal"], "tasks"),
        (&whole["journal"], &rows["journal"], "missions"),
        (whole, rows, "sessions"),
        (whole, rows, "grants"),
        (whole, rows, "threads"),
        (whole, rows, "questions"),
        (whole, rows, "conditions"),
    ] {
        let mut all = list(whole, part).into_iter();
        for row in list(rows, part) {
            assert!(all.any(|one| one == row), "{part}: {row}");
        }
    }
    for key in ["view", "schema", "actor", "seat", "own_report_sequence"] {
        assert_eq!(whole[key], rows[key], "{key}");
    }
}

#[test]
fn each_loop_decides_the_same_on_its_own_rows_as_on_every_row() {
    in_a_child(|root| {
        let f = Fixture::new(root);
        f.answer();
        f.warn();
        f.apply("trust-1", "main-a", json!({"operation":"question","thread":RUNNING,"basis":f.basis(RUNNING),"body":"Trust it?","options":[],"respondent":"commander","affects":[]}));
        let whole = store::workers_view(root, "main-a").unwrap();

        let rows = f.rows(&WorkerRows::Resume);
        part_of(&whole, &rows);
        for task in [WAITING, REPORTED] {
            assert!(named(&rows["journal"]["tasks"], task).is_object(), "{task}");
        }

        for swept in [&rows, &f.rows(&WorkerRows::Readings)] {
            part_of(&whole, swept);
            let mut all = list(&whole, "conditions");
            all.retain(|row| row["subject"].as_str().unwrap().starts_with("Worker "));
            assert_eq!(all.len(), 3);
            assert_eq!(list(swept, "conditions"), all);
        }

        for (name, task) in [
            ("runner", RUNNING),
            ("waiter", WAITING),
            ("loser", LOST),
            ("holder", LOST),
        ] {
            let rows = f.rows(&WorkerRows::Worker {
                name: name.into(),
                work: task.into(),
            });
            part_of(&whole, &rows);
            assert_eq!(list(&rows["journal"], "tasks").len(), 1);
            let decide = |view: &Value| -> Vec<Value> {
                let mine = |key: &str, at: &str| -> Vec<Value> {
                    let mut all = list(view, key);
                    all.retain(|row| row[at] == name);
                    all
                };
                let work = named(&view["journal"]["tasks"], task);
                let warned = format!("Worker {name} ");
                let mut warnings = list(view, "conditions");
                warnings.retain(|row| row["subject"].as_str().unwrap().starts_with(&warned));
                let mut trust = list(view, "questions");
                trust.retain(|q| q["thread"] == task);
                vec![
                    named(
                        &view["journal"]["missions"],
                        work["mission"].as_str().unwrap(),
                    ),
                    named(&view["threads"], task),
                    named(&view["sessions"], name),
                    named(&view["grants"], &format!("{name}-grant")),
                    json!(mine("threads", "session")),
                    json!(mine("grants", "session")),
                    json!(trust),
                    json!(warnings),
                    work,
                ]
            };
            let told = decide(&whole);
            assert_eq!(told, decide(&rows), "{name}");
            assert!(
                told[..4].iter().all(Value::is_object) || name == "loser",
                "{name}"
            );
            let counts = [&told[6], &told[7]].map(|rows| rows.as_array().unwrap().len());
            let expected = match name {
                "runner" => [1, 2],
                "waiter" => [0, 1],
                _ => [0, 0],
            };
            assert_eq!(counts, expected, "{name}");
        }
    });
}

#[test]
fn an_answered_wait_starts_again_only_when_the_accepted_work_it_named_is_read() {
    in_a_child(|root| {
        let f = Fixture::new(root);
        for (key, after) in [("named", json!([RUNNING])), ("plain", json!([]))] {
            f.apply(key, "waiter", json!({"operation":"wait","task":WAITING,"expected":f.expected(WAITING),"sortie":f.sortie(WAITING),"reason":"Need an answer","resume_when":"Main replies","uncertain":false,"after":after,"commit":"a".repeat(40)}));
        }
        f.answer();
        let (endpoint, asked) = serve(root, |_| ());
        let starts = || {
            part_of(
                &store::workers_view(root, "main-a").unwrap(),
                &f.rows(&WorkerRows::Resume),
            );
            asked.lock().unwrap().clear();
            resume::configured(root, &endpoint).unwrap();
            let asked = asked.lock().unwrap();
            asked.contains(&format!("commands {WAITING}"))
        };
        assert!(!starts(), "the named work still runs");
        f.apply("done", "runner", json!({"operation":"report","task":RUNNING,"expected":f.expected(RUNNING),"sortie":f.sortie(RUNNING),"summary":"Done","evidence":[{"reference":"fixture","observation":"Seen"}]}));
        f.apply("accept", "commander", json!({"operation":"assess","task":RUNNING,"expected":f.expected(RUNNING),"report":"ws-done","verdict":"accept","summary":"Fine","evidence":[{"reference":"fixture","observation":"Counterexample: Not done.\nRuled out by reading it."}]}));
        assert!(starts(), "the named work is accepted");
        let goals: Vec<String> = [WAITING, RUNNING]
            .iter()
            .map(|task| {
                let sql = "SELECT json_extract(document,'$.mission') FROM tasks WHERE id=?1";
                f.db.query_row(sql, [task], |r| r.get(0)).unwrap()
            })
            .collect();
        assert_ne!(goals[0], goals[1], "the named work serves another goal");
        f.apply("reopen", "commander", json!({"operation":"revise","task":RUNNING,"expected":f.expected(RUNNING),"title":"Look again","requirements":"1. Check it","consumer":"commander","reason":"Fixture"}));
        assert!(!starts(), "the named work is open again");
        f.apply("cancel", "commander", json!({"operation":"cancel","task":RUNNING,"expected":f.expected(RUNNING),"reason":"Fixture"}));
        assert!(!starts(), "the named work is cancelled");
    });
}

fn serve(root: &Path, met: impl Fn(&str) + Send + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/agent-company", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (root, seen) = (root.to_owned(), asked.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut lines = reader.by_ref().lines().map(|line| line.unwrap());
            let first = lines.next().unwrap();
            let sent = lines.by_ref().take_while(|line| !line.is_empty());
            let sent = sent.filter_map(|line| {
                let line = line.to_ascii_lowercase();
                line.strip_prefix("content-length: ")?.parse().ok()
            });
            let sent: Option<usize> = sent.last();
            let mut request = vec![0; sent.unwrap_or(0)];
            reader.read_exact(&mut request).unwrap();
            let mut route = first.split(' ').nth(1).unwrap().to_owned();
            met(&route);
            let rows = match route.ends_with("rows=resume") {
                true => WorkerRows::Resume,
                false => WorkerRows::Readings,
            };
            let body = store::worker_rows(&root, "main-a", &rows)
                .unwrap()
                .to_string();
            if route.ends_with("commands") {
                let request: Value = serde_json::from_slice(&request).unwrap();
                route = format!(
                    "commands {}",
                    request["command"]["thread"].as_str().unwrap()
                );
            }
            seen.lock().unwrap().push(route);
            write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (endpoint, asked)
}

#[test]
fn the_resume_loop_rests_until_the_store_changes_or_a_deadline_passes() {
    in_a_child(|root| {
        let f = Fixture::new(root);
        let (endpoint, asked) = serve(root, |_| ());
        let tick = || {
            asked.lock().unwrap().clear();
            let rest = resume::configured(root, &endpoint).unwrap();
            (rest.unwrap(), asked.lock().unwrap().clone())
        };
        let (rest, reads) = tick();
        assert_eq!(rest, Duration::from_secs(60), "nothing is asked again");
        assert_eq!(reads.len(), 1, "{reads:?}");
        assert!(reads[0].ends_with("rows=resume"), "{reads:?}");

        f.warn();
        let (rest, reads) = tick();
        assert_eq!(
            rest,
            Duration::from_secs(2),
            "a slot can end without a stored change"
        );
        assert!(
            reads.iter().any(|route| route.ends_with("rows=readings")),
            "{reads:?}"
        );
    });
}

#[test]
fn a_turn_that_starts_while_an_answered_task_is_returned_keeps_the_next_one() {
    in_a_child(|root| {
        let f = Fixture::new(root);
        f.answer();
        repository(root);
        let repo = root.join("repo");
        let tasks = list(&f.rows(&WorkerRows::Resume)["journal"], "tasks");
        let mut answered = tasks.iter().filter_map(|task| task["id"].as_str());
        let last = answered
            .rfind(|id| [WAITING, REPORTED].contains(id))
            .unwrap()
            .to_owned();
        let returned = |arrives: bool| {
            let (repo, last) = (repo.clone(), last.clone());
            let (endpoint, asked) = serve(root, move |route| {
                if arrives && route.ends_with("commands") {
                    let owner = format!("{}1", holdings::prefix(&last));
                    slots::claim(&repo, &owner, "HEAD").unwrap();
                }
            });
            resume::configured(root, &endpoint).unwrap();
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .filter(|route| route.starts_with("commands "))
                .count()
        };
        assert_eq!(
            returned(false),
            2,
            "both are answered and nobody holds them"
        );
        assert_eq!(
            returned(true),
            1,
            "the turn that began after the first keeps the second"
        );
    });
}
