use super::*;
use crate::process_support::fixture;

const REPOSITORY: &str = "owner/repo";

struct World {
    dir: tempfile::TempDir,
    main: String,
    base: String,
    open: Vec<Value>,
}

impl World {
    fn repo(&self) -> &Path {
        self.dir.path()
    }

    fn git(&self, args: &[&str]) -> String {
        line(self.repo(), args).unwrap()
    }

    /// A worker commit on its own branch from the first base, optionally merged into main.
    fn source(&mut self, name: &str, merged: bool) -> String {
        self.git(&["switch", "-qc", name, &self.base.clone()]);
        fs::write(self.repo().join(name), name).unwrap();
        self.git(&["add", name]);
        self.git(&["commit", "-qm", name]);
        let commit = self.git(&["rev-parse", "HEAD"]);
        self.git(&["switch", "-q", "main"]);
        if merged {
            self.git(&["merge", "-q", "--no-ff", "-m", "land", name]);
            self.main = self.git(&["rev-parse", "HEAD"]);
            self.git(&["update-ref", "refs/remotes/origin/main", &self.main.clone()]);
        }
        commit
    }

    fn task(&self, db: &Connection, name: &str, phase: &str, commit: &str) {
        let report = format!("report-{name}");
        let task = json!({"id":format!("task-{name}"),"state":{"phase":phase},"latest_report":report,
            "reports":[{"id":report,"commit":commit,"outcome":"delivered",
                "evidence":[{"reference":"ac:queue","observation":"routine"}]}]});
        if name != "ungated" {
            db.execute(
                "INSERT INTO workspace_report_gates VALUES(?1,'pass')",
                [&report],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO tasks VALUES(?1,?2)",
            [format!("task-{name}"), task.to_string()],
        )
        .unwrap();
    }

    /// The pull request the queue would have published for this report on the first base.
    fn publish(&mut self, number: u64, name: &str, head: &str) {
        let identity = storage::digest(format!("report-{name}:{}", self.base).as_bytes());
        let owner = json!({"full_name":REPOSITORY});
        self.open.push(
            json!({"number":number,"node_id":"pr","state":"open","body":"Automated integration.",
            "head":{"ref":github_publish::branch(&identity).unwrap(),"sha":head,"repo":owner},
            "base":{"ref":"main","repo":owner}}),
        );
    }

    fn integration(&self, source: &str) -> String {
        serial::integrate(self.repo(), &self.base, source)
            .unwrap()
            .unwrap()
            .0
    }

    fn run(&self, queue: &str, now: u64) -> Vec<String> {
        let gh = GitHub {
            repository: REPOSITORY,
            executable: &self.repo().join("gh"),
        };
        let queue = [(queue.into(), "report".into())];
        pass(self.repo(), self.repo(), &gh, &queue, now, 1).unwrap()
    }

    fn count(&self, file: &str) -> usize {
        fs::read_to_string(self.repo().join(file)).map_or(0, |text| text.lines().count())
    }
}

fn world() -> (World, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut w = World {
        dir,
        main: String::new(),
        base: String::new(),
        open: Vec::new(),
    };
    w.git(&["init", "-qb", "main"]);
    w.git(&["config", "user.name", "Worker"]);
    w.git(&["config", "user.email", concat!("worker@", "example.test")]);
    w.git(&["commit", "-q", "--allow-empty", "-m", "base"]);
    w.base = w.git(&["rev-parse", "HEAD"]);
    w.git(&["update-ref", "refs/remotes/origin/main", &w.base.clone()]);
    fixture(&w.repo().join("gh"), "unit-retire");
    let db = Connection::open(w.repo().join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT NOT NULL);
        CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT NOT NULL, status TEXT NOT NULL);
        CREATE TABLE landing_install_fence(task TEXT PRIMARY KEY, report TEXT NOT NULL, merged_commit TEXT NOT NULL);
        CREATE TABLE workspace_report_gates(report TEXT PRIMARY KEY, status TEXT NOT NULL);",
    )
    .unwrap();
    (w, db)
}

#[test]
fn only_an_identified_integration_whose_source_reached_main_is_closed() {
    let (mut w, db) = world();
    // 1: landed and judged. 2: unmerged work still waiting. 3: the right name on another head.
    // 4: landed through another report while the queue still works on this one.
    // 5: unmerged work of a cancelled task. 6: installed and awaiting judgement. 7: a fork.
    // 8: landed, with an installation fence. 9: landed through a sibling while its task waits.
    // 10: unmerged and reported, but no candidate of the queue.
    for (number, name, merged, phase) in [
        (1, "landed", true, "accepted"),
        (2, "waiting", false, "waiting"),
        (3, "impostor", true, "accepted"),
        (4, "live", true, "reported"),
        (5, "dropped", false, "cancelled"),
        (6, "installed", true, "reported"),
        (7, "fork", true, "accepted"),
        (8, "fenced", true, "accepted"),
        (9, "paused", true, "waiting"),
        (10, "ungated", false, "reported"),
    ] {
        let source = w.source(name, merged);
        w.task(&db, name, phase, &source);
        let head = if name == "impostor" {
            let tree = w.git(&["rev-parse", &format!("{source}^{{tree}}")]);
            let base = w.base.clone();
            w.git(&[
                "commit-tree",
                &tree,
                "-p",
                &base,
                "-p",
                &source,
                "-m",
                "by hand",
            ])
        } else {
            w.integration(&source)
        };
        w.publish(number, name, &head);
    }
    w.open[6]["head"]["repo"]["full_name"] = json!("other/repo");
    fs::write(
        w.repo().join("open"),
        Value::from(w.open.clone()).to_string(),
    )
    .unwrap();
    db.execute_batch(
        "INSERT INTO landing_progress VALUES('task-live','report-live','active');
        INSERT INTO landing_progress VALUES('task-installed','report-installed','done');
        INSERT INTO landing_install_fence VALUES('task-fenced','report-fenced','0');",
    )
    .unwrap();
    let ends = |lines: &[String], tails: &[&str]| {
        assert_eq!(lines.len(), tails.len(), "{lines:?}");
        for (line, tail) in lines.iter().zip(tails) {
            assert!(line.ends_with(tail), "{line} does not end with {tail}");
        }
    };
    let kept = [
        "is not on main and task task-waiting is waiting",
        "its head differs from the queue's integration of its parents",
        "is on main but the queue has not finished task task-live",
        "task task-dropped is cancelled. Close it if the work was abandoned or landed as another commit",
        "is on main but the queue has not finished task task-fenced",
        "is on main but the queue has not finished task task-paused",
        "is not on main and task task-ungated is reported",
    ];
    // A lost reply is reported and tried again only after the wait.
    fs::write(w.repo().join("lose"), "").unwrap();
    let failed = w.run("first", 100);
    assert!(
        failed[0].starts_with("Integration PR #1 not closed."),
        "{failed:?}"
    );
    ends(&failed[1..], &kept);
    assert_eq!(w.run("first", 99 + RETRY_SECONDS), failed);
    assert_eq!((w.count("listed"), w.count("closed")), (1, 1));
    // One closure a pass, and the rest of the backlog on the next pass without waiting.
    fs::remove_file(w.repo().join("lose")).unwrap();
    let after = 100 + RETRY_SECONDS;
    let lines = w.run("first", after);
    ends(&lines, &kept);
    assert!(
        lines[0].starts_with("Integration PR #2 stays open. source"),
        "{lines:?}"
    );
    assert_eq!((w.count("listed"), w.count("closed")), (2, 2));
    assert_eq!(w.run("first", after), lines);
    assert_eq!((w.count("listed"), w.count("closed")), (3, 3));
    let closed: Vec<Value> = fs::read_to_string(w.repo().join("closed"))
        .unwrap()
        .lines()
        .map(|sent| serde_json::from_str(sent).unwrap())
        .collect();
    let paths: Vec<&str> = closed
        .iter()
        .map(|sent| sent["path"].as_str().unwrap())
        .collect();
    let pull = |number: u64| format!("repos/owner/repo/pulls/{number}");
    assert_eq!(paths, [pull(1), pull(1), pull(6)]);
    let request = &closed[1]["request"];
    assert_eq!(request["state"], "closed");
    let body = request["body"].as_str().unwrap();
    assert!(
        body.starts_with("Automated integration.\n\n---\nClosed by the ac queue."),
        "{body}"
    );
    assert!(body.contains(&w.main) && body.contains(&w.base), "{body}");
    // Nothing changed: the provider is not read again and the lines stay.
    assert_eq!(
        (w.run("first", after + 1), w.count("listed")),
        (lines.clone(), 3)
    );
    // A task a line names changed phase: the line is read again.
    db.execute(
        "UPDATE tasks SET document=json_set(document,'$.state.phase','cancelled') WHERE id='task-waiting'",
        [],
    )
    .unwrap();
    let judged = w.run("first", after + 2);
    assert!(
        judged[0].contains("task-waiting is cancelled. Close it"),
        "{judged:?}"
    );
    assert_eq!(w.count("listed"), 4);
    // The queue changed beside a merge hold, an installation or a red main: nothing is read.
    for hold in [
        PENDING.to_owned(),
        format!("{PENDING}.red"),
        "landing-install.json".into(),
    ] {
        fs::write(w.repo().join(&hold), "{}").unwrap();
        let waiting = w.run("second", after + 3);
        assert_eq!(w.count("listed"), 4, "{hold}");
        assert_eq!(
            waiting.len(),
            if hold.ends_with("red") { 8 } else { 7 },
            "{waiting:?}"
        );
        fs::remove_file(w.repo().join(hold)).unwrap();
    }
    assert_eq!(
        (
            w.run("second", after + 4),
            w.count("listed"),
            w.count("closed")
        ),
        (judged, 5, 3)
    );
}

#[test]
fn the_condition_line_names_only_what_main_has_to_close_or_identify() {
    let row = |pr: u64, disposition: &str| json!({"pr":pr,"disposition":disposition,"task":"task-a","phase":"cancelled","reason":"its head cannot be read"});
    let quiet =
        json!({"complete":true,"integrations":[row(1, "queued"), row(2, "kept"), row(3, "close")]});
    assert_eq!(summary(&quiet), None);
    let mixed = json!({"complete":false,"integrations":[row(1,"queued"),row(2,"kept"),row(4,"unknown"),row(5,"left")]});
    assert_eq!(
        summary(&mixed).unwrap(),
        "Integration PRs left for main: #4 its head cannot be read; #5 task task-a cancelled without its commit on main, close if abandoned; listing incomplete"
    );
}
