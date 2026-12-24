use super::{
    client, cron_recovery, fresh, limit_recovery, lost_seat,
    reclaim::{self, named},
    resume, sweep,
};
use crate::workspace::store::{self, WorkerRows};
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
        f.apply("wait", "waiter", json!({"operation":"wait","task":WAITING,"expected":f.expected(WAITING),"sortie":f.sortie(WAITING),"reason":"Need an answer","resume_when":"Main replies","uncertain":false}));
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

fn in_a_child(run: impl FnOnce(&Path)) {
    let dir = tempfile::tempdir().unwrap();
    if std::env::var_os("AC_LOOP_FIXTURE").is_some() {
        return run(dir.path());
    }
    let test = std::thread::current();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test.name().unwrap(), "--nocapture"])
        .env("AC_LOOP_FIXTURE", "1")
        .env("AC_REPOSITORIES", dir.path().join("repositories.json"))
        .env("AC_SLOTS", dir.path().join("slots"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && said.contains("1 passed"),
        "{child:?}"
    );
}

fn list(view: &Value, key: &str) -> Vec<Value> {
    view[key].as_array().unwrap().clone()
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
        let restarts = |view: &Value| -> Vec<String> {
            let tasks = list(&view["journal"], "tasks");
            let asked = tasks.iter().filter_map(|task| {
                let all = crate::journal::prerequisites::decoded(&tasks);
                let work = resume::asked(&f.db, task, &all, "main-a").unwrap()?;
                let held = ["waiter", "reporter", "runner"]
                    .map(|who| resume::waiting_owner(&tasks, who, task["id"].as_str().unwrap()));
                Some(format!("{} {work:?} {held:?}", task["id"]))
            });
            asked.collect()
        };
        let told = restarts(&whole);
        assert_eq!(told, restarts(&rows));
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told.iter().all(|one| one.contains("true")), "{told:?}");

        for swept in [&rows, &f.rows(&WorkerRows::Readings)] {
            part_of(&whole, swept);
            let mut all = list(&whole, "conditions");
            all.retain(|row| row["subject"].as_str().unwrap().starts_with("Worker "));
            assert_eq!(all.len(), 3);
            assert_eq!(list(swept, "conditions"), all);
            assert!(sweep::may_have_worker_rows(swept) && sweep::may_have_worker_rows(&whole));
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
            let id = json!(task);
            let decide = |view: &Value| -> Vec<Value> {
                let row = |list: &Value, id: &str| json!(named(list, "id", &json!(id)));
                let mine = |key: &str, at: &str| -> Vec<Value> {
                    list(view, key)
                        .into_iter()
                        .filter(|row| row[at] == name)
                        .collect()
                };
                let sortie = f.sortie(task);
                vec![
                    row(&view["journal"]["tasks"], task),
                    row(&view["threads"], task),
                    row(&view["sessions"], name),
                    row(&view["grants"], &format!("{name}-grant")),
                    json!(mine("threads", "session")),
                    json!(mine("grants", "session")),
                    json!(
                        list(&view["journal"], "tasks")
                            .iter()
                            .flat_map(|t| list(t, "sorties"))
                            .filter(|s| s["owner"] == name)
                            .collect::<Vec<_>>()
                    ),
                    json!(
                        list(view, "questions").iter().any(|q| q["thread"] == task
                            && q["id"].as_str().unwrap().starts_with("trust-"))
                    ),
                    json!(lost_seat::lost_to_other(view, &id, name)),
                    json!(lost_seat::route_left(view, task, name)),
                    json!(
                        reclaim::conversation(view, &id, name)
                            .map_err(|e| e.to_string())
                            .ok()
                    ),
                    json!(reclaim::source(view, &id).unwrap()),
                    json!(limit_recovery::authorize(view, task, sortie.as_str(), name)),
                    json!(
                        [
                            reclaim::subject(name),
                            reclaim::exit_subject(name),
                            reclaim::live_subject(name)
                        ]
                        .map(|s| fresh::row(view, Some("main-a"), &s).cloned())
                    ),
                    json!(fresh::row(view, Some(name), &reclaim::limit_subject(name))),
                ]
            };
            let told = decide(&whole);
            assert_eq!(told, decide(&rows), "{name}");
            let (lost, trusted, limited) = (name == "loser", name == "runner", name == "runner");
            assert_eq!(
                (&told[8], &told[7]),
                (&json!(lost), &json!(trusted)),
                "{name}"
            );
            assert_eq!(told[14].is_object(), limited, "{name}");
            assert_eq!(
                told[12] == json!({"Ok":null}),
                matches!(name, "runner" | "holder"),
                "{name}"
            );
        }
    });
}

#[test]
fn an_answered_wait_starts_again_only_when_the_accepted_work_it_named_is_read() {
    in_a_child(|root| {
        let f = Fixture::new(root);
        for (key, after) in [("named", json!([RUNNING])), ("plain", json!([]))] {
            f.apply(key, "waiter", json!({"operation":"wait","task":WAITING,"expected":f.expected(WAITING),"sortie":f.sortie(WAITING),"reason":"Need an answer","resume_when":"Main replies","uncertain":false,"after":after}));
        }
        f.answer();
        let starts = |view: &Value| {
            let tasks = list(&view["journal"], "tasks");
            let all = crate::journal::prerequisites::decoded(&tasks);
            let task = tasks.iter().find(|task| task["id"] == WAITING).unwrap();
            resume::asked(&f.db, task, &all, "main-a")
                .unwrap()
                .is_some()
        };
        let both = || {
            let rows = f.rows(&WorkerRows::Resume);
            let whole = store::workers_view(root, "main-a").unwrap();
            part_of(&whole, &rows);
            (starts(&whole), starts(&rows))
        };
        assert_eq!(both(), (false, false), "the named work still runs");
        f.apply("done", "runner", json!({"operation":"report","task":RUNNING,"expected":f.expected(RUNNING),"sortie":f.sortie(RUNNING),"summary":"Done","evidence":[{"reference":"fixture","observation":"Seen"}]}));
        f.apply("accept", "commander", json!({"operation":"assess","task":RUNNING,"expected":f.expected(RUNNING),"report":"ws-done","verdict":"accept","summary":"Fine","evidence":[{"reference":"fixture","observation":"Counterexample: Not done.\nRuled out by reading it."}]}));
        assert_eq!(both(), (true, true), "the named work is accepted");
        let goals: Vec<String> = [WAITING, RUNNING]
            .iter()
            .map(|task| {
                let sql = "SELECT json_extract(document,'$.mission') FROM tasks WHERE id=?1";
                f.db.query_row(sql, [task], |r| r.get(0)).unwrap()
            })
            .collect();
        assert_ne!(goals[0], goals[1], "the named work serves another goal");
        f.apply("reopen", "commander", json!({"operation":"revise","task":RUNNING,"expected":f.expected(RUNNING),"title":"Look again","requirements":"1. Check it","consumer":"commander","reason":"Fixture"}));
        assert_eq!(both(), (false, false), "the named work is open again");
        f.apply("cancel", "commander", json!({"operation":"cancel","task":RUNNING,"expected":f.expected(RUNNING),"reason":"Fixture"}));
        assert_eq!(both(), (false, false), "the named work is cancelled");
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
            reader.read_exact(&mut vec![0; sent.unwrap_or(0)]).unwrap();
            let route = first.split(' ').nth(1).unwrap().to_owned();
            met(&route);
            let rows = match route.ends_with("rows=resume") {
                true => WorkerRows::Resume,
                false => WorkerRows::Readings,
            };
            let body = store::worker_rows(&root, "main-a", &rows)
                .unwrap()
                .to_string();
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
        let key = root.join("main.key");
        std::fs::write(&key, "main-a:secret").unwrap();
        let tick = || {
            asked.lock().unwrap().clear();
            let rest = resume::tick(root, &endpoint, &key).unwrap();
            (rest.unwrap(), asked.lock().unwrap().clone())
        };
        let (rest, reads) = tick();
        assert_eq!(rest, Duration::from_secs(60), "nothing is asked again");
        assert_eq!(reads.len(), 1, "{reads:?}");
        assert!(reads[0].ends_with(client::RESUME), "{reads:?}");

        f.warn();
        let (rest, reads) = tick();
        assert_eq!(
            rest,
            Duration::from_secs(2),
            "a slot can end without a stored change"
        );
        assert!(
            reads.iter().any(|route| route.ends_with(client::READINGS)),
            "{reads:?}"
        );
    });
}

fn repository(root: &Path) {
    let user = ["-c", "user.name=T", "-c", "user.email=fixture"];
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "First"];
    let commit = [&["-C", "repo"], &user[..], &commit].concat();
    for args in [&["init", "--quiet", "repo"][..], &commit] {
        let mut git = std::process::Command::new("git");
        assert!(git.current_dir(root).args(args).status().unwrap().success());
    }
}

#[test]
fn a_turn_that_starts_while_an_answered_task_is_returned_keeps_the_next_one() {
    in_a_child(|root| {
        let f = Fixture::new(root);
        f.answer();
        repository(root);
        let repo = root.join("repo");
        let key = root.join("main.key");
        std::fs::write(&key, "main-a:secret").unwrap();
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
                    let owner = cron_recovery::owner("codex").unwrap();
                    let claim = crate::slots::claim(&repo, &owner, "HEAD").unwrap();
                    let (tree, token) = (claim["tree"].as_str(), claim["token"].as_str());
                    let log = Path::new("/dev/null");
                    cron_recovery::starting(
                        Path::new(tree.unwrap()),
                        token.unwrap(),
                        &owner,
                        Some(&last),
                        &[],
                        log,
                    )
                    .unwrap();
                }
            });
            resume::tick(root, &endpoint, &key).unwrap();
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .filter(|route| route.ends_with("commands"))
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

#[cfg(target_os = "linux")]
#[path = "slot_reuse_tests.rs"]
mod slot_reuse;
