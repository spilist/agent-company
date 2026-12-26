use super::{Workspace, helpers, review_wait, run, wait};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

pub(super) struct Queue {
    pub w: Workspace,
    pub root: PathBuf,
    pub repo: PathBuf,
    pub base: String,
    lanes: bool,
}

#[derive(Clone)]
pub(super) struct Lane {
    pub name: &'static str,
    pub number: u64,
    pub run: u64,
    pub head: String,
    pub base: String,
    pub pr: Value,
}

impl Lane {
    pub fn task(&self) -> String {
        format!("ws-{}-task", self.name)
    }
    pub fn report(&self) -> String {
        format!("ws-{}-report", self.name)
    }
    pub fn ready(&self) -> Value {
        json!({"id":12,"user":{"login":"spilist"},
            "body":format!("Independent review · Ready\nReviewed head: {}\nBase: {}\n\nNo blockers.", self.head, self.base)})
    }
}

impl Queue {
    pub fn start(names: &[&str]) -> (Self, Vec<String>) {
        Self::over(names, true, "none")
    }

    pub fn single(names: &[&str], arrival: &str) -> (Self, Vec<String>) {
        Self::over(names, false, arrival)
    }

    fn over(names: &[&str], lanes: bool, arrival: &str) -> (Self, Vec<String>) {
        let (w, reports) = review_wait::setup_with(names, lanes, arrival);
        let root = w.directory.path().canonicalize().unwrap();
        let repo = root.join("builtin-checkout");
        let base = run(&repo, &["rev-parse", "main"]);
        let queue = Self {
            w,
            root,
            repo,
            base,
            lanes,
        };
        queue.green(&queue.base);
        (queue, reports)
    }

    pub fn file(&self, kind: &str, key: impl std::fmt::Display) -> String {
        match kind {
            _ if self.lanes => format!("lanes/{kind}-{key}"),
            "pull" => "pr".to_owned(),
            _ => kind.to_owned(),
        }
    }

    pub fn save(&self, name: &str, value: &Value) {
        let staged = self.root.join("staging");
        fs::write(&staged, value.to_string()).unwrap();
        fs::rename(staged, self.root.join(name)).unwrap();
    }

    pub fn green(&self, sha: &str) {
        helpers::green(|name, value| self.save(name, &value), sha);
    }

    pub fn wait(&self, phase: &str, check: impl Fn() -> bool) {
        wait(&self.root, phase, check);
    }

    pub fn restart(&mut self) {
        self.w.stop();
        self.w.start();
    }

    pub fn lines(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.root.join(name))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub fn posts(&self) -> Vec<Value> {
        let bytes = fs::read(self.root.join("created")).unwrap_or_default();
        serde_json::Deserializer::from_slice(&bytes)
            .into_iter()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    pub fn exists(&self, sql: &str) -> bool {
        let db = rusqlite::Connection::open(self.w.store.join("journal.sqlite3")).unwrap();
        db.prepare(sql).unwrap().exists([]).unwrap()
    }

    pub fn publishing(&self) -> Vec<String> {
        let db = rusqlite::Connection::open(self.w.store.join("journal.sqlite3")).unwrap();
        db.prepare("SELECT report FROM landing_checks WHERE json_valid(snapshot) AND json_type(snapshot,'$.publishing')='true'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    pub fn holders(&self) -> usize {
        self.publishing().len()
    }

    pub fn parked(&self, lane: &Lane) -> bool {
        self.exists(&format!(
            "SELECT 1 FROM landing_checks WHERE report='{}' AND json_extract(snapshot,'$.review_wait')=1 AND json_extract(snapshot,'$.publishing') IS NULL",
            lane.report()
        ))
    }

    pub fn untouched(&self) {
        assert!(!self.root.join("sent").exists());
        assert!(!self.repo.join(".git/ac-landing-pending").exists());
    }

    pub fn in_ci(&self, lane: &Lane) {
        self.wait("CI in flight", || {
            helpers::pending(&self.root, &lane.head) > 0
        });
    }

    pub fn polls(&self) {
        let _ = fs::remove_file(self.root.join("polls"));
        fs::write(self.root.join("count-polls"), "").unwrap();
        self.wait("polls", || self.lines("polls").len() >= 4);
        fs::remove_file(self.root.join("count-polls")).unwrap();
    }

    pub fn created(&self, commit: &str) -> Option<(String, String)> {
        self.posts().iter().find_map(|post| {
            let branch = post["head"].as_str().unwrap().to_owned();
            let head = run(&self.repo, &["rev-parse", &format!("origin/{branch}")]);
            let parents = run(&self.repo, &["show", "-s", "--format=%P", &head]);
            (parents == format!("{} {commit}", self.base)).then_some((branch, head))
        })
    }

    pub fn integration(&self, name: &'static str, commit: &str, number: u64) -> Lane {
        self.wait(name, || self.created(commit).is_some());
        let (branch, head) = self.created(commit).unwrap();
        let owner = json!({"full_name":"spilist/agent-company"});
        let pr = json!({"number":number,"node_id":format!("pr-{number}"),"state":"open","mergeable":true,
            "draft":false,"head":{"ref":branch,"sha":head,"repo":owner},
            "base":{"ref":"main","sha":self.base,"repo":owner},"changed_files":1,"user":{"login":"worker"}});
        Lane {
            name,
            number,
            run: if self.lanes { number * 10 } else { 9 },
            head,
            base: self.base.clone(),
            pr,
        }
    }

    pub fn expose(&self, lane: &Lane, comments: &Value) {
        let changed = run(
            &self.repo,
            &[
                "diff",
                "--name-only",
                &format!("{}^2^", lane.head),
                &format!("{}^2", lane.head),
            ],
        );
        self.save(&self.file("pull", lane.number), &lane.pr);
        self.save(
            &self.file("files", lane.number),
            &json!([{"filename":changed,"status":"added"}]),
        );
        self.save(&self.file("comments", lane.number), comments);
        self.save(lane.pr["head"]["ref"].as_str().unwrap(), &lane.pr);
    }

    pub fn publish(&self, name: &'static str, commit: &str, number: u64) -> Lane {
        let lane = self.integration(name, commit, number);
        self.save(&self.file("pull", number), &lane.pr);
        self.ci(&lane, "in_progress", Value::Null);
        self.expose(&lane, &json!([lane.ready()]));
        lane
    }

    pub fn reply(&self, lane: &Lane, body: &str) {
        let file = self.file("comments", lane.number);
        let mut comments: Value =
            serde_json::from_slice(&fs::read(self.root.join(&file)).unwrap()).unwrap();
        let id = 12 + comments.as_array().unwrap().len();
        comments
            .as_array_mut()
            .unwrap()
            .push(json!({"id":id,"user":{"login":"worker"},"body":body}));
        self.save(&file, &comments);
    }

    pub fn ci(&self, lane: &Lane, status: &str, conclusion: Value) {
        self.attempt(lane, 1, status, conclusion);
    }

    pub fn attempt(&self, lane: &Lane, attempt: u64, status: &str, conclusion: Value) {
        let run = |id: u64, number: u64| {
            json!({"id":id,"run_attempt":attempt,"event":"pull_request","name":"Verify","head_sha":lane.head,
                "head_branch":if number == lane.number { lane.pr["head"]["ref"].clone() } else { json!("another") },
                "status":status,"conclusion":conclusion,
                "pull_requests":[{"number":number,"head":lane.pr["head"],"base":lane.pr["base"]}]})
        };
        let mut runs = vec![run(lane.run, lane.number)];
        if self.root.join("same-head").exists() {
            runs.insert(0, run(lane.run + 1, 99));
        }
        let listed = self.file("pull", lane.number);
        let pull: Value =
            serde_json::from_slice(&fs::read(self.root.join(listed)).unwrap()).unwrap();
        if pull["state"] == "closed" {
            for run in &mut runs {
                run["pull_requests"] = json!([]);
            }
        }
        self.save(&self.file("ci", &lane.head), &json!({"workflow_runs":runs}));
    }

    pub fn rerun(&self, lane: &Lane) {
        self.save(
            &self.file("jobs", lane.run),
            &json!({"jobs":[{"name":"rust","conclusion":"failure"}]}),
        );
        self.ci(lane, "completed", json!("failure"));
        self.wait("one rerun", || {
            self.lines("reruns").contains(&lane.run.to_string())
        });
    }

    pub fn fail(&self, lane: &Lane) {
        self.rerun(lane);
        self.attempt(lane, 2, "completed", json!("failure"));
    }

    pub fn logged(&self, text: &str) {
        self.wait(text, || {
            self.lines("server.stderr")
                .iter()
                .any(|line| line.contains(text))
        });
    }

    pub fn merge_of(&self, lane: &Lane) -> (String, String) {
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

    pub fn verify(&self, lane: &Lane) {
        let (merge, tree) = self.merge_of(lane);
        let run = lane.run;
        let job = |name: &str, steps: Value| {
            json!({"name":name,"run_id":run,"run_attempt":1,"head_sha":lane.head,
                "status":"completed","conclusion":"success","steps":steps})
        };
        let step = |name: String| json!({"name":name,"status":"completed","conclusion":"success"});
        self.save(
            &self.file("jobs", run),
            &json!({"total_count":2,"jobs":[job("verify", json!([
                step(format!("Record tree for PR #{} base {} merge {merge}", lane.number, lane.base)),
                step(format!("Verified tree {tree}"))])), job("docs", json!([]))]}),
        );
        self.ci(lane, "completed", json!("success"));
    }

    pub fn judge(&self, lane: &Lane, verdict: &str) {
        let review = helpers::review(&self.w, &lane.task(), &lane.head, None);
        self.w.apply(
            &format!("{verdict}-{}", lane.number),
            "worker-b",
            json!({"operation":"comment","landing_review":true,"thread":lane.task(),"report":lane.report(),
            "body":json!({"review":review,"verdict":verdict}).to_string()}),
        );
    }

    pub fn close(&self, lane: &Lane) {
        let mut closed = lane.pr.clone();
        closed["state"] = json!("closed");
        closed["merged_at"] = Value::Null;
        self.save(&self.file("pull", lane.number), &closed);
        self.save(lane.pr["head"]["ref"].as_str().unwrap(), &closed);
        self.ci(lane, "in_progress", Value::Null);
    }

    pub fn repaired(&self, lane: &Lane, cause: &str) {
        self.wait("repair request", || {
            self.exists(&format!(
                "SELECT 1 FROM landing_progress p JOIN workspace_comments c ON c.thread=p.task
                 WHERE p.report='{}' AND p.status='retry' AND c.id GLOB 'repair-*' AND instr(c.body,'{cause}')",
                lane.report()
            ))
        });
    }

    pub fn repairing(&self, lane: &Lane) {
        self.repaired(lane, "검토가 막았습니다");
    }

    pub fn sent(&self) -> Option<String> {
        let bytes = fs::read(self.root.join("sent")).ok()?;
        let request: Value = serde_json::from_slice(&bytes).ok()?;
        request["sha"].as_str().map(str::to_owned)
    }

    pub fn merged(&mut self, lane: &Lane) {
        self.merge_overtaken(lane, None);
    }

    pub fn merge_overtaken(&mut self, lane: &Lane, newer: Option<&str>) {
        let merge = self.confirm(lane);
        let tip = format!("{}:refs/heads/main", newer.unwrap_or(&merge));
        run(&self.repo, &["push", "-q", "origin", &tip]);
        self.green(&merge);
        self.base = merge;
    }

    pub fn confirm(&self, lane: &Lane) -> String {
        let (merge, tree) = self.merge_of(lane);
        self.save(
            "commit",
            &json!({"sha":merge,"tree":{"sha":tree},
            "parents":[{"sha":lane.base},{"sha":lane.head}]}),
        );
        let mut closed = lane.pr.clone();
        closed["merged"] = json!(true);
        closed["state"] = json!("closed");
        closed["merged_at"] = json!("2026-12-22T00:00:00Z");
        closed["merge_commit_sha"] = json!(merge);
        let pull = if self.lanes {
            self.file("pull", lane.number)
        } else {
            "merged".to_owned()
        };
        self.save(&pull, &closed);
        merge
    }

    pub fn installed(&self) {
        let revision = self.w.store.join("runtime/current/revision");
        self.wait("installation", || {
            !self.repo.join(".git/ac-landing-pending").exists()
                && fs::read_to_string(&revision).is_ok_and(|now| now == self.base)
        });
        assert_eq!(run(&self.repo, &["rev-parse", "main"]), self.base);
        fs::remove_file(self.root.join("sent")).unwrap();
        fs::remove_file(self.root.join("launches")).unwrap();
    }
}
