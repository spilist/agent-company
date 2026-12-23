use super::*;

#[path = "stops.rs"]
mod stops;

struct Queue {
    w: Workspace,
    root: std::path::PathBuf,
    repo: std::path::PathBuf,
    base: String,
}

struct Lane {
    name: &'static str,
    number: u64,
    head: String,
    base: String,
    pr: Value,
}

impl Lane {
    fn run(&self) -> u64 {
        self.number * 10
    }
    fn task(&self) -> String {
        format!("ws-{}-task", self.name)
    }
    fn report(&self) -> String {
        format!("ws-{}-report", self.name)
    }
}

impl Queue {
    fn start(names: &[&str]) -> (Self, Vec<String>) {
        let (w, reports) = review_wait::setup_with(names, true, "none");
        let root = w.directory.path().canonicalize().unwrap();
        let repo = root.join("builtin-checkout");
        let base = run(&repo, &["rev-parse", "main"]);
        let queue = Self {
            w,
            root,
            repo,
            base,
        };
        queue.green(&queue.base);
        (queue, reports)
    }

    fn save(&self, name: &str, value: &Value) {
        let staged = self.root.join("staging");
        fs::write(&staged, value.to_string()).unwrap();
        fs::rename(staged, self.root.join(name)).unwrap();
    }

    fn green(&self, sha: &str) {
        helpers::green(|name, value| self.save(name, &value), sha);
    }

    fn wait(&self, phase: &str, check: impl Fn() -> bool) {
        wait(&self.root, phase, check);
    }

    fn restart(&mut self) {
        self.w.stop();
        self.w.start();
    }

    fn lines(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.root.join(name))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn posts(&self) -> Vec<Value> {
        let bytes = fs::read(self.root.join("created")).unwrap_or_default();
        serde_json::Deserializer::from_slice(&bytes)
            .into_iter()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn exists(&self, sql: &str) -> bool {
        let db = rusqlite::Connection::open(self.w.store.join("journal.sqlite3")).unwrap();
        db.prepare(sql).unwrap().exists([]).unwrap()
    }

    fn holders(&self) -> usize {
        let db = rusqlite::Connection::open(self.w.store.join("journal.sqlite3")).unwrap();
        db.query_row(
            "SELECT count(*) FROM landing_checks WHERE json_extract(snapshot,'$.publishing')=1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
        .try_into()
        .unwrap()
    }

    fn polls(&self) {
        let _ = fs::remove_file(self.root.join("polls"));
        fs::write(self.root.join("count-polls"), "").unwrap();
        self.wait("polls", || self.lines("polls").len() >= 4);
        fs::remove_file(self.root.join("count-polls")).unwrap();
    }

    fn created(&self, commit: &str) -> Option<(String, String)> {
        self.posts().iter().find_map(|post| {
            let branch = post["head"].as_str().unwrap().to_owned();
            let head = run(&self.repo, &["rev-parse", &format!("origin/{branch}")]);
            let parents = run(&self.repo, &["show", "-s", "--format=%P", &head]);
            (parents == format!("{} {commit}", self.base)).then_some((branch, head))
        })
    }

    fn publish(&self, name: &'static str, commit: &str, number: u64) -> Lane {
        self.wait(name, || self.created(commit).is_some());
        let (branch, head) = self.created(commit).unwrap();
        let owner = json!({"full_name":"spilist/agent-company"});
        let pr = json!({"number":number,"node_id":format!("pr-{number}"),"state":"open","mergeable":true,
            "draft":false,"head":{"ref":branch,"sha":head,"repo":owner},
            "base":{"ref":"main","sha":self.base,"repo":owner},"changed_files":1,"user":{"login":"worker"}});
        let lane = Lane {
            name,
            number,
            head,
            base: self.base.clone(),
            pr,
        };
        let file = |kind: &str| format!("lanes/{kind}-{number}");
        self.save(&file("pull"), &lane.pr);
        self.save(&file("files"), &json!([{"filename":name,"status":"added"}]));
        self.save(&file("comments"), &json!([{"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {}\nBase: {}\n\nNo blockers.", lane.head, lane.base)}]));
        self.ci(&lane, "in_progress", Value::Null);
        self.save(&branch, &lane.pr);
        lane
    }

    fn ci(&self, lane: &Lane, status: &str, conclusion: Value) {
        self.attempt(lane, 1, status, conclusion);
    }

    fn attempt(&self, lane: &Lane, attempt: u64, status: &str, conclusion: Value) {
        let run = |id: u64, number: u64| {
            json!({"id":id,"run_attempt":attempt,"event":"pull_request","name":"Verify","head_sha":lane.head,
                "head_branch":if number == lane.number { lane.pr["head"]["ref"].clone() } else { json!("another") },
                "status":status,"conclusion":conclusion,
                "pull_requests":[{"number":number,"head":lane.pr["head"],"base":lane.pr["base"]}]})
        };
        let mut runs = vec![run(lane.run(), lane.number)];
        if self.root.join("same-head").exists() {
            runs.insert(0, run(lane.run() + 1, 99));
        }
        let listed = format!("lanes/pull-{}", lane.number);
        let pull: Value =
            serde_json::from_slice(&fs::read(self.root.join(listed)).unwrap()).unwrap();
        if pull["state"] == "closed" {
            for run in &mut runs {
                run["pull_requests"] = json!([]);
            }
        }
        self.save(
            &format!("lanes/ci-{}", lane.head),
            &json!({"workflow_runs":runs}),
        );
    }

    fn rerun(&self, lane: &Lane) {
        self.save(
            &format!("lanes/jobs-{}", lane.run()),
            &json!({"jobs":[{"name":"rust","conclusion":"failure"}]}),
        );
        self.ci(lane, "completed", json!("failure"));
        self.wait("one rerun", || {
            self.lines("reruns").contains(&lane.run().to_string())
        });
    }

    fn fail(&self, lane: &Lane) {
        self.rerun(lane);
        self.attempt(lane, 2, "completed", json!("failure"));
    }

    fn logged(&self, text: &str) {
        self.wait(text, || {
            self.lines("server.stderr")
                .iter()
                .any(|line| line.contains(text))
        });
    }

    fn merge_of(&self, lane: &Lane) -> (String, String) {
        let tree = run(
            &self.repo,
            &["rev-parse", &format!("{}^{{tree}}", lane.head)],
        );
        let out = std::process::Command::new("git")
            .current_dir(&self.repo)
            .env("GIT_AUTHOR_DATE", "2026-12-22T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2026-12-22T00:00:00Z")
            .args(["commit-tree", &tree, "-p", &lane.base, "-p", &lane.head])
            .args(["-m", "merge"])
            .output()
            .unwrap();
        assert!(out.status.success());
        (
            String::from_utf8(out.stdout).unwrap().trim().to_owned(),
            tree,
        )
    }

    fn verify(&self, lane: &Lane) {
        let (merge, tree) = self.merge_of(lane);
        let run = lane.run();
        let job = |name: &str, steps: Value| {
            json!({"name":name,"run_id":run,"run_attempt":1,"head_sha":lane.head,
                "status":"completed","conclusion":"success","steps":steps})
        };
        let step = |name: String| json!({"name":name,"status":"completed","conclusion":"success"});
        self.save(
            &format!("lanes/jobs-{run}"),
            &json!({"total_count":2,"jobs":[job("verify", json!([
                step(format!("Record tree for PR #{} base {} merge {merge}", lane.number, lane.base)),
                step(format!("Verified tree {tree}"))])), job("docs", json!([]))]}),
        );
        self.ci(lane, "completed", json!("success"));
    }

    fn judge(&self, lane: &Lane, verdict: &str) {
        let review = helpers::review(&self.w, &lane.task(), &lane.head, None);
        self.w.apply(
            &format!("{verdict}-{}", lane.number),
            "worker-b",
            json!({"operation":"comment","landing_review":true,"thread":lane.task(),"report":lane.report(),
            "body":json!({"review":review,"verdict":verdict}).to_string()}),
        );
    }

    fn close(&self, lane: &Lane) {
        let mut closed = lane.pr.clone();
        closed["state"] = json!("closed");
        closed["merged_at"] = Value::Null;
        self.save(&format!("lanes/pull-{}", lane.number), &closed);
        self.save(lane.pr["head"]["ref"].as_str().unwrap(), &closed);
        self.ci(lane, "in_progress", Value::Null);
    }

    fn repaired(&self, lane: &Lane, cause: &str) {
        self.wait("repair request", || {
            self.exists(&format!(
                "SELECT 1 FROM landing_progress p JOIN workspace_comments c ON c.thread=p.task
                 WHERE p.report='{}' AND p.status='retry' AND c.id GLOB 'repair-*' AND instr(c.body,'{cause}')",
                lane.report()
            ))
        });
    }

    fn sent(&self) -> Option<String> {
        let bytes = fs::read(self.root.join("sent")).ok()?;
        let request: Value = serde_json::from_slice(&bytes).ok()?;
        request["sha"].as_str().map(str::to_owned)
    }

    fn merged(&mut self, lane: &Lane) {
        let (merge, tree) = self.merge_of(lane);
        run(
            &self.repo,
            &["push", "-q", "origin", &format!("{merge}:refs/heads/main")],
        );
        self.save(
            "commit",
            &json!({"sha":merge,"tree":{"sha":tree},
            "parents":[{"sha":lane.base},{"sha":lane.head}]}),
        );
        self.green(&merge);
        let mut closed = lane.pr.clone();
        closed["merged"] = json!(true);
        closed["state"] = json!("closed");
        closed["merged_at"] = json!("2026-12-22T00:00:00Z");
        closed["merge_commit_sha"] = json!(merge);
        self.save(&format!("lanes/pull-{}", lane.number), &closed);
        self.base = merge;
    }

    fn installed(&self) {
        let revision = self.w.store.join("runtime/current/revision");
        self.wait("installation", || {
            !self.repo.join(".git/ac-landing-pending").exists()
                && fs::read_to_string(&revision).is_ok_and(|now| now == self.base)
        });
        fs::remove_file(self.root.join("sent")).unwrap();
        fs::remove_file(self.root.join("launches")).unwrap();
    }
}

#[test]
fn a_failed_integration_frees_only_its_own_lane_and_a_merge_strands_the_other() {
    let (mut q, commits) = Queue::start(&["first", "second", "third+second"]);
    let first = q.publish("first", &commits[0], 7);
    let second = q.publish("second", &commits[1], 8);
    q.wait("both running", || {
        [&first, &second]
            .iter()
            .all(|lane| helpers::pending(&q.root, &lane.head) > 0)
    });
    q.restart();
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2), "two lanes at most");

    q.fail(&first);
    q.repaired(&first, "rust");
    let third = q.publish("third", &commits[2], 9);
    assert_eq!((q.posts().len(), q.holders()), (3, 2));
    assert!(
        q.lines("cancelled").is_empty(),
        "a finished run needs no stop"
    );

    q.judge(&second, "pass");
    q.verify(&second);
    q.wait("merge request", || q.sent().is_some());
    assert_eq!(q.sent().unwrap(), second.head);
    q.judge(&third, "pass");
    q.verify(&third);
    q.restart();
    q.wait("unconfirmed merge", || {
        q.lines("server.stderr")
            .iter()
            .any(|line| line.contains("Merge unconfirmed"))
    });
    assert_eq!(q.lines("merges").len(), 1);
    q.ci(&third, "in_progress", Value::Null);

    let activating = q.root.join("unit-status.fixture");
    fs::write(&activating, "unit-activating").unwrap();
    q.merged(&second);
    q.wait("installation reserved", || {
        q.w.store.join("landing-install.json").exists()
    });
    q.polls();
    assert!(q.lines("cancelled").is_empty());
    assert!(q.exists(
        "SELECT 1 FROM landing_checks WHERE report='ws-third-report' AND json_extract(snapshot,'$.publishing')=1"
    ));
    fs::remove_file(activating).unwrap();
    q.installed();
    q.repaired(&third, "conflicts with main");
    assert_eq!(q.lines("cancelled"), [third.run().to_string()]);
    assert_eq!((q.posts().len(), q.lines("merges").len()), (3, 1));
}

#[test]
fn when_both_pass_one_merges_and_the_other_is_checked_and_judged_again_on_new_main() {
    let (mut q, commits) = Queue::start(&["first", "second", "foreign"]);
    let mut lanes = vec![
        q.publish("first", &commits[0], 7),
        q.publish("second", &commits[1], 8),
    ];
    for lane in &lanes {
        q.judge(lane, "pass");
    }
    for lane in &lanes {
        q.verify(lane);
    }
    q.wait("merge request", || q.sent().is_some());
    let winner = lanes.remove(usize::from(q.sent().unwrap() == lanes[1].head));
    let loser = lanes.remove(0);
    assert_eq!(q.sent().unwrap(), winner.head);
    q.restart();
    q.merged(&winner);
    q.installed();

    let commit = &commits[usize::from(loser.name == "second")];
    let again = q.publish(loser.name, commit, 10);
    assert_ne!(again.head, loser.head);
    q.verify(&again);
    q.restart();
    helpers::review(&q.w, &again.task(), &again.head, None);
    q.polls();
    assert!(
        q.sent().is_none(),
        "the earlier pass covers the earlier base only"
    );
    q.judge(&again, "pass");
    q.wait("second merge request", || q.sent().is_some());
    assert_eq!(q.sent().unwrap(), again.head);
    q.merged(&again);
    q.installed();
    assert_eq!(q.lines("merges").len(), 2);
    assert_eq!(q.posts().len(), 3);
    assert!(q.repo.join("first").exists() && q.repo.join("second").exists());

    for (name, refused) in [
        ("third", "AC_LANDING_GITHUB_REPO=owner/repo"),
        ("fourth", "AC_LANDING_MANAGED_INSTALL=0"),
    ] {
        fs::write(q.root.join("builtin-landing"), refused).unwrap();
        q.restart();
        review_wait::deliver(&mut q.w, &q.repo, name, "main", &[name]);
        q.restart();
        q.logged("Landing serves only the ac queue");
    }
    for table in ["landing_progress", "landing_checks"] {
        assert!(!q.exists(&format!(
            "SELECT 1 FROM {table} WHERE report IN ('ws-foreign-report','ws-third-report','ws-fourth-report')"
        )));
    }
}

#[test]
fn a_blocker_frees_its_lane_while_verify_still_runs() {
    let (mut q, commits) = Queue::start(&["first", "second", "third", "fourth"]);
    let first = q.publish("first", &commits[0], 7);
    let second = q.publish("second", &commits[1], 8);
    fs::write(q.root.join("refuse-cancel"), "").unwrap();
    q.judge(&first, "blocker");
    q.wait("refused stop", || !q.lines("refused").is_empty());
    q.polls();
    assert_eq!((q.posts().len(), q.holders()), (2, 2));
    fs::remove_file(q.root.join("refuse-cancel")).unwrap();
    q.repaired(&first, "검토가 막았습니다");
    assert_eq!(q.lines("cancelled"), [first.run().to_string()]);
    q.publish("third", &commits[2], 9);

    fs::write(q.root.join("refuse-cancel"), "").unwrap();
    let before = q.lines("refused").len();
    q.judge(&second, "blocker");
    q.wait("second stop", || q.lines("refused").len() > before);
    q.w.stop();
    q.ci(&second, "completed", json!("cancelled"));
    q.w.start();
    q.repaired(&second, "검토가 막았습니다");
    q.publish("fourth", &commits[3], 10);
    assert!(q.sent().is_none() && q.lines("merges").is_empty());
}

#[test]
fn a_withdrawn_report_with_an_unknown_publication_costs_one_lane() {
    let (mut q, commits) = Queue::start(&["first", "second", "third"]);
    q.wait("creation without a reply", || {
        q.created(&commits[0]).is_some()
    });
    let second = q.publish("second", &commits[1], 8);
    q.w.apply(
        "withdraw-first",
        "commander",
        json!({"operation":"cancel","task":"ws-first-task",
        "expected":q.w.basis_for("ws-first-task"),"reason":"Withdraw before GitHub lists the PR"}),
    );
    q.restart();
    q.fail(&second);
    q.repaired(&second, "rust");
    q.publish("third", &commits[2], 9);
    assert_eq!((q.posts().len(), q.holders()), (3, 2));
    assert!(q.exists(
        "SELECT 1 FROM landing_checks WHERE report='ws-first-report' AND json_extract(snapshot,'$.publishing')=1"
    ));
}

#[test]
fn a_failed_screen_capture_does_not_stop_the_other_lane() {
    for (failure, evidence) in [
        ("product-observation", "invalid"),
        ("pause-driver", "unavailable"),
    ] {
        let (q, commits) = Queue::start(&["first+web/second", "second"]);
        let first = q.publish("first", &commits[0], 7);
        let second = q.publish("second", &commits[1], 8);
        q.save(
            "lanes/files-7",
            &json!([{"filename":"web/second","status":"added"}]),
        );
        super::screen::photos_and_link(&q.root);
        fs::write(q.root.join(failure), "").unwrap();
        let (merge, _) = q.merge_of(&first);
        run(
            &q.repo,
            &[
                "push",
                "-q",
                "origin",
                &format!("+{merge}:refs/pull/7/merge"),
            ],
        );
        q.judge(&first, "pass");
        q.verify(&first);
        let captures = q.repo.join(".git/ac-screens");
        let recorded = match evidence {
            "invalid" => captures.join(format!("{merge}.invalid.json")),
            _ => captures.join(&merge).join("screens.json"),
        };
        q.wait("failed capture", || recorded.exists());
        q.judge(&second, "pass");
        q.verify(&second);
        q.wait("other lane merges", || q.sent().is_some());
        assert_eq!(q.sent().unwrap(), second.head, "{failure}");
    }
}
