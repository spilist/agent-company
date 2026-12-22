//! Built-in GitHub provider. It is only selected by explicit operator configuration.
use super::{Result, Work, github::GitHub, github_publish};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

struct Config {
    repo: String,
    checkout: PathBuf,
    store: PathBuf,
    gh: PathBuf,
    git: PathBuf,
    reviewer: Option<PathBuf>,
}

impl Config {
    fn from_env() -> Result<Self> {
        let required = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| format!("Set {name} for the GitHub landing provider"))
        };
        Ok(Self {
            repo: std::env::var("AC_LANDING_GITHUB_REPO")?,
            checkout: PathBuf::from(required("AC_LANDING_GITHUB_CHECKOUT")?).canonicalize()?,
            store: PathBuf::from(required("AC_STORE")?).canonicalize()?,
            gh: std::env::var_os("AC_LANDING_GITHUB_GH")
                .map(PathBuf::from)
                .unwrap_or_else(|| "gh".into()),
            git: std::env::var_os("AC_LANDING_GITHUB_GIT")
                .map(PathBuf::from)
                .unwrap_or_else(|| "git".into()),
            reviewer: std::env::var_os("AC_LANDING_REVIEW_CMD")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
        })
    }

    /// Recheck the report and repository binding at the adapter boundary.
    fn validate_work(&self, work: &Work) -> Result<()> {
        use rusqlite::OptionalExtension;
        let db = crate::storage::read_database(&self.store.join("journal.sqlite3"))?;
        let slug = super::supervisor::builtin_scope(&db, Path::new("builtin:github"))?
            .ok_or("GitHub provider repository scope missing")?;
        let doc: Option<String> = db
            .query_row(
                "SELECT document FROM tasks WHERE id=?1",
                [&work.task],
                |r| r.get(0),
            )
            .optional()?;
        let task: Value = serde_json::from_str(&doc.ok_or("Report task missing")?)?;
        let current = task["state"]["phase"] == "reported"
            && task["latest_report"] == work.report
            && task["reports"].as_array().is_some_and(|items| {
                items.iter().any(|item| {
                    item["id"] == work.report
                        && item["outcome"] == "delivered"
                        && item["commit"] == work.commit
                })
            });
        if !current || super::supervisor::task_repository(&db, &task)? != slug {
            return Err("Report or repository binding is no longer current".into());
        }
        Ok(())
    }
    fn review_cache_key(work: &Work) -> String {
        format!("{}:{}:{}", work.task, work.report, work.commit)
    }
    fn cached_review(&self, work: &Work) -> Result<Option<(String, String)>> {
        let path = self.store.join("landing-github-review.json");
        if !path.exists() {
            return Ok(None);
        }
        let item: Value = serde_json::from_slice(&fs::read(path)?)?;
        let key = Self::review_cache_key(work);
        let entry = &item[&key];
        if entry.is_null() {
            return Ok(None);
        }
        let verdict = entry["verdict"].as_str().map(str::to_owned);
        let detail = entry["detail"].as_str().map(str::to_owned);
        match (verdict, detail) {
            (Some(v), Some(d)) if matches!(v.as_str(), "pass" | "blocker") => Ok(Some((v, d))),
            _ => Ok(None),
        }
    }
    fn cache_review(&self, work: &Work, verdict: &str, detail: &str) -> Result<()> {
        if !matches!(verdict, "pass" | "blocker") {
            return Ok(());
        }
        let path = self.store.join("landing-github-review.json");
        let mut item: Value = if path.exists() {
            serde_json::from_slice(&fs::read(&path)?)?
        } else {
            json!({})
        };
        item[&Self::review_cache_key(work)] = json!({"verdict":verdict,"detail":detail});
        let mut tmp = tempfile::NamedTempFile::new_in(&self.store)?;
        write!(tmp, "{}", serde_json::to_string(&item)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(&path)?;
        fs::File::open(&self.store)?.sync_all()?;
        Ok(())
    }
    fn diff_for(&self, base: Option<&str>, commit: &str) -> String {
        let owned = base
            .filter(|b| super::oid(b))
            .map(|b| format!("{b}...{commit}"))
            .unwrap_or_else(|| commit.to_owned());
        let args: Vec<&str> = if base.is_some_and(super::oid) {
            vec!["diff", "--no-ext-diff", &owned]
        } else {
            vec!["show", "--format=", "--no-ext-diff", commit]
        };
        let mut command = Command::new(&self.git);
        command
            .current_dir(&self.checkout)
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(&args);
        match super::bounded_nested(command, &[], Duration::from_secs(15)) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if text.len() > 65536 {
                    let mut cut = 65536;
                    while cut > 0 && !text.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    format!("{}\n... [diff truncated at 64KiB]", &text[..cut])
                } else {
                    text
                }
            }
            Err(_) => String::new(),
        }
    }

    /// Independent review via one non-interactive reviewer run; missing/invalid is "unknown", never a pass.
    fn reviewer(&self, work: &Work, base: Option<&str>) -> (String, String) {
        if let Ok(Some((verdict, detail))) = self.cached_review(work) {
            return (verdict, detail);
        }
        let Some(reviewer) = &self.reviewer else {
            return (
                "unknown".into(),
                "검토 없음: AC_LANDING_REVIEW_CMD 미설정으로 검토자를 부를 수 없음".into(),
            );
        };
        let (requirements, evidence) = match self.review_inputs(work) {
            Ok(v) => v,
            Err(e) => {
                return (
                    "unknown".into(),
                    format!("검토 없음: 요구사항/증거를 읽을 수 없음 ({e})"),
                );
            }
        };
        let diff = self.diff_for(base, &work.commit);
        let input = json!({
            "task": work.task,
            "report": work.report,
            "commit": work.commit,
            "base": base,
            "requirements": requirements,
            "evidence": evidence,
            "diff": diff,
            "instruction": include_str!("Landing Review Lens.md")
        });
        let (verdict, detail) = run_reviewer(reviewer, &input);
        let _ = self.cache_review(work, &verdict, &detail);
        (verdict, detail)
    }
    fn review_inputs(&self, work: &Work) -> Result<(String, Value)> {
        use rusqlite::OptionalExtension;
        let db = crate::storage::read_database(&self.store.join("journal.sqlite3"))?;
        let doc: Option<String> = db
            .query_row(
                "SELECT document FROM tasks WHERE id=?1",
                [&work.task],
                |r| r.get(0),
            )
            .optional()?;
        let task: Value = serde_json::from_str(&doc.ok_or("Report task missing")?)?;
        let requirements = task["revisions"]
            .as_array()
            .and_then(|r| r.last())
            .and_then(|r| r["requirements"].as_str())
            .unwrap_or("")
            .to_owned();
        let evidence = task["reports"]
            .as_array()
            .and_then(|rs| rs.iter().find(|r| r["id"] == work.report))
            .and_then(|r| r["evidence"].as_array())
            .cloned()
            .unwrap_or_default();
        Ok((requirements, json!(evidence)))
    }
    fn owner(work: &Work) -> String {
        format!(
            "landing-{}",
            &crate::storage::digest(work.report.as_bytes())[..24]
        )
    }
    fn held(&self, work: &Work) -> Result<Option<(String, PathBuf)>> {
        let owner = Self::owner(work);
        let list = crate::slots::list()?;
        let matches: Vec<_> = list["slots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["owner"] == owner)
            .collect();
        if matches.len() > 1 {
            return Err("Multiple install slots share this report owner".into());
        }
        matches
            .first()
            .map(|slot| {
                Ok((
                    slot["token"].as_str().ok_or("Slot token missing")?.into(),
                    PathBuf::from(slot["tree"].as_str().ok_or("Slot tree missing")?),
                ))
            })
            .transpose()
    }
    fn git(&self, checkout: &Path, args: &[&str]) -> Result<String> {
        let mut command = Command::new(&self.git);
        command
            .current_dir(checkout)
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(args);
        Ok(String::from_utf8(super::bounded_nested(
            command,
            &[],
            Duration::from_secs(15),
        )?)?
        .trim()
        .into())
    }
    fn verified_tree(&self, work: &Work, commit: &str) -> Result<Option<PathBuf>> {
        let Some((_, tree)) = self.held(work)? else {
            return Ok(None);
        };
        let shared = |tree: &Path| -> Result<PathBuf> {
            let path = self.git(tree, &["rev-parse", "--git-common-dir"])?;
            Ok(tree.join(path).canonicalize()?)
        };
        if shared(&tree)? != shared(&self.checkout)?
            || self.git(&tree, &["rev-parse", "HEAD"])? != commit
            || !self
                .git(
                    &tree,
                    &["status", "--porcelain", "--untracked-files=normal"],
                )?
                .is_empty()
        {
            return Err("Reserved install slot is not the clean merged checkout".into());
        }
        Ok(Some(tree))
    }
    fn fenced(&self, work: &Work, commit: &str) -> Result<()> {
        let db = crate::storage::read_database(&self.store.join("journal.sqlite3"))?;
        let present: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1 AND report=?2 AND merged_commit=?3)", rusqlite::params![work.task, work.report, commit], |r| r.get(0))?;
        if !present {
            return Err("Exact report and commit must be fenced before this effect".into());
        }
        Ok(())
    }
    fn installed(&self, work: &Work) -> Result<Option<String>> {
        let path = self.store.join("landing-github-installed.json");
        if !path.exists() {
            return Ok(None);
        }
        let item: Value = serde_json::from_slice(&fs::read(path)?)?;
        if item["report"] != work.report {
            return Ok(None);
        }
        Ok(item["commit"]
            .as_str()
            .filter(|s| super::oid(s))
            .map(str::to_owned))
    }
    fn rejected(&self, work: &Work) -> Result<bool> {
        let path = self.store.join("landing-github-rejected.json");
        if !path.exists() {
            return Ok(false);
        }
        let item: Value = serde_json::from_slice(&fs::read(path)?)?;
        Ok(item["report"] == work.report && item["head"] == work.commit)
    }
    fn remember_rejected(&self, work: &Work) -> Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(&self.store)?;
        write!(tmp, "{}", json!({"report":work.report,"head":work.commit}))?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.store.join("landing-github-rejected.json"))?;
        fs::File::open(&self.store)?.sync_all()?;
        Ok(())
    }
    fn prepare(&self, work: &Work, commit: &str) -> Result<()> {
        if !super::oid(commit) {
            return Err("Merged commit is invalid".into());
        }
        self.fenced(work, commit)?;
        let tree = match self.verified_tree(work, commit)? {
            Some(tree) => tree,
            None => {
                // Fetch only from the qualified repository and use a bounded slot, never the host's tree.
                github_publish::verify_remote(&self.git, &self.checkout, &self.repo)?;
                self.git(&self.checkout, &["fetch", "--no-tags", "origin", "main"])?;
                if self.git(
                    &self.checkout,
                    &["rev-parse", "--verify", &format!("{commit}^{{commit}}")],
                )? != commit
                {
                    return Err("Merged commit was not fetched from main".into());
                }
                self.git(
                    &self.checkout,
                    &["merge-base", "--is-ancestor", commit, "FETCH_HEAD"],
                )?;
                let slot = crate::slots::claim(&self.checkout, &Self::owner(work), commit)?;
                PathBuf::from(slot["tree"].as_str().ok_or("Slot tree missing")?)
            }
        };
        super::installer::private_tools(&tree)?;
        self.verified_tree(work, commit)?
            .ok_or("Prepared install slot disappeared")?;
        Ok(())
    }
    fn confirm(&self, work: &Work, commit: &str) -> Result<()> {
        self.fenced(work, commit)?;
        if fs::read_to_string(self.store.join("runtime/current/revision"))?.trim() != commit {
            return Err("Installed runtime does not match merged commit".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.store)?;
        write!(tmp, "{}", json!({"report":work.report,"commit":commit}))?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.store.join("landing-github-installed.json"))?;
        fs::File::open(&self.store)?.sync_all()?;
        if let Some((token, _)) = self.held(work)? {
            crate::slots::release(&token, false)?;
        }
        Ok(())
    }
}

/// Read the process exit, bytes and conditions for Lean `reviewerVerdict`.
/// A failed run, invalid JSON or unrecognized top-level verdict yields unknown.
/// For a recognized verdict, any blocked condition blocks the review.
pub(super) fn run_reviewer(reviewer: &Path, input: &Value) -> (String, String) {
    let output = super::bounded_nested(
        Command::new(reviewer),
        &serde_json::to_vec(input).unwrap_or_default(),
        Duration::from_secs(55),
    );
    let (answer, cause) = match output.map(|bytes| serde_json::from_slice::<Value>(&bytes)) {
        Err(e) => (None, Some(format!("검토자 실행 실패 ({e})"))),
        Ok(Err(_)) => (None, Some("검토자 출력이 구조화된 JSON이 아님".to_owned())),
        Ok(Ok(out)) => (Some(out), None),
    };
    let out = answer.unwrap_or(Value::Null);
    let stated = out["verdict"].as_str().map(str::to_owned);
    let mut conditions = Vec::new();
    let mut blocked = false;
    for c in out["conditions"].as_array().into_iter().flatten() {
        let cv = c["verdict"].as_str().unwrap_or("unknown");
        blocked |= cv == "blocker";
        conditions.push(format!(
            "{} {cv} ({})",
            c["condition"].as_str().unwrap_or("조건"),
            c["basis"].as_str().unwrap_or("")
        ));
    }
    let verdict =
        super::generated::reviewer_verdict(&stated, blocked).unwrap_or_else(|| "unknown".into());
    let cause = cause.or_else(|| {
        // The same vocabulary test as reviewerVerdict's first branch.
        let answered =
            super::generated::review_answered(&stated) || stated.as_deref() == Some("unknown");
        (!answered).then(|| "검토자 verdict가 pass/blocker/unknown 중 하나가 아님".to_owned())
    });
    if let Some(cause) = cause {
        return (verdict, format!("검토 없음: {cause}"));
    }
    let extra = out["detail"].as_str().unwrap_or("");
    let detail = [extra.to_owned(), conditions.join("; ")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    if detail.is_empty() {
        (verdict.clone(), format!("독립 검토 {verdict}"))
    } else {
        (verdict.clone(), format!("독립 검토 {verdict}: {detail}"))
    }
}

fn pull_revisions(remote: &Value) -> Result<(&str, &str)> {
    let head = remote["head"]["sha"]
        .as_str()
        .filter(|v| super::oid(v))
        .ok_or("Pull head missing")?;
    let base = remote["base"]["sha"]
        .as_str()
        .filter(|v| super::oid(v))
        .ok_or("Pull base missing")?;
    Ok((head, base))
}

fn already_failing(failed: &[String], main: &[String]) -> bool {
    let suite = |job: &str| job.split(" (").next().unwrap_or_default().to_owned();
    !failed.is_empty()
        && failed
            .iter()
            .all(|job| main.iter().any(|red| suite(red) == suite(job)))
}

#[test]
fn a_failure_that_moved_to_another_part_is_already_failing_on_main() {
    let jobs = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let main = jobs(&["rust (1)", "verify"]);
    assert!(already_failing(&jobs(&["rust (2)", "verify"]), &main));
    assert!(already_failing(&jobs(&["rust"]), &main));
    assert!(!already_failing(&jobs(&["web"]), &main));
    assert!(!already_failing(&[], &main));
}

fn evaluate(config: &Config, request: &Value) -> Result<Value> {
    let gh = GitHub {
        repository: &config.repo,
        executable: &config.gh,
    };
    if request["operation"].as_str() == Some("main_state") {
        let (main_ci, main_head, main_run) = gh.main_state()?;
        return Ok(json!({"main_ci":main_ci,"main_head":main_head,"main_run":main_run}));
    }
    let work: Work = serde_json::from_value(request["work"].clone())?;
    crate::journal::store::validate_key(&work.task)?;
    crate::journal::store::validate_key(&work.report)?;
    if !super::oid(&work.commit) {
        return Err("Report commit is invalid".into());
    }
    config.validate_work(&work)?;
    let lookup = || {
        github_publish::lookup_updated(
            &config.repo,
            &work.report,
            &work.commit,
            &config.checkout,
            &config.gh,
        )
    };
    match request["operation"].as_str() {
        Some("observe") => {
            let (main_ci, main_head, main_run) = gh.main_state()?;
            let Some(pull) = lookup()? else {
                let internal = config.reviewer(&work, None);
                let external = (
                    "unknown".to_owned(),
                    "외부 검토 없음: PR이 아직 없음 (대기)".to_owned(),
                );
                let (review, review_detail) = super::external::combine(internal, external);
                return Ok(
                    json!({"mode":"sha","exists":false,"head":null,"base":null,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":false,"merged_commit":null,"installed_commit":null,"main_ci":main_ci,"main_head":main_head,"run_id":null,"failed_jobs":[],"already_failing":false,"review":review,"review_detail":review_detail}),
                );
            };
            github_publish::confirm_observed(
                &config.store,
                &config.repo,
                &work.report,
                &work.commit,
                &pull,
            )?;
            let (pr_number, remote) = gh.refresh_pull(&pull)?;
            let (head, base) = pull_revisions(&remote)?;
            if pull["head"]["sha"] != head {
                return Err("Pull changed during observation".into());
            }
            let merged = if remote["merged"] == true {
                Some(
                    remote["merge_commit_sha"]
                        .as_str()
                        .filter(|s| super::oid(s))
                        .ok_or("Merged commit missing")?,
                )
            } else {
                None
            };
            if let Some(merged) = merged {
                if !gh.contains(head, merged)? {
                    return Err(
                        "Merged pull is not the fenced, submitted head; reconcile externally"
                            .into(),
                    );
                }
                if config.fenced(&work, head).is_err() && config.fenced(&work, merged).is_err() {
                    return Err(
                        "Merged pull has no matching durable fence; reconcile externally".into(),
                    );
                }
            }
            let (ci, run_id, failed_jobs) = gh.detail(head)?;
            let main_jobs = main_run
                .as_deref()
                .map(|id| gh.jobs(id))
                .unwrap_or_default();
            let already =
                ci.as_deref() == Some("failure") && already_failing(&failed_jobs, &main_jobs);
            let installed = config.installed(&work)?;
            let tested_merge = merged.unwrap_or(head);
            let conflict = remote["mergeable"] == false
                || remote["mergeable_state"] == "dirty"
                || config.rejected(&work)?;
            let internal = config.reviewer(&work, Some(base));
            let (external, request) = gh.external(&config.store, &work, pr_number, head, base)?;
            let (review, review_detail) = super::external::combine(internal, external);
            let mut observation = json!({"mode":"sha","exists":true,"head":head,"base":base,"tested_head":head,"tested_base":base,"tested_merge":tested_merge,"ci":ci,"conflict":conflict,"merged_commit":merged,"installed_commit":installed.as_deref().filter(|v| Some(*v) == merged),"main_ci":main_ci,"main_head":main_head,"run_id":run_id,"failed_jobs":failed_jobs,"already_failing":already,"review":review,"review_detail":review_detail});
            observation["review_request"] =
                json!(request.filter(|_| merged.is_none() && review == "unknown"));
            // After a successful install, release the retained checkout promptly.
            if let Some(merged) = merged {
                if let Some(tree) = config.verified_tree(&work, merged)? {
                    observation["checkout"] = json!(tree);
                }
                if installed.as_deref() == Some(merged)
                    && let Some((token, _)) = config.held(&work)?
                {
                    crate::slots::release(&token, false)?;
                }
            }
            Ok(observation)
        }
        Some("open") => {
            github_publish::publish(
                &config.repo,
                &work.report,
                &work.commit,
                &config.checkout,
                &config.gh,
                &config.git,
                &config.store,
            )?;
            Ok(json!({"ok":true}))
        }
        Some("rerun") => {
            let pull = lookup()?.ok_or("Pull request missing")?;
            let (_, remote) = gh.refresh_pull(&pull)?;
            let (head, _) = pull_revisions(&remote)?;
            if head != work.commit || remote["merged"] == true {
                return Err("Pull changed before rerun; re-observe".into());
            }
            let (_, run_id, _) = gh.detail(head)?;
            let run_id = run_id.ok_or("Rerun target missing")?;
            gh.rerun(&run_id)?;
            Ok(json!({"ok":true}))
        }
        Some("merge") => {
            let pull = lookup()?.ok_or("Pull request missing")?;
            let (number, remote) = gh.refresh_pull(&pull)?;
            let (head, base) = pull_revisions(&remote)?;
            config.fenced(&work, head)?;
            if head != work.commit
                || request["expected_head"] != head
                || request["expected_base"] != base
                || remote["merged"] == true
                || gh.detail(head)?.0.as_deref() != Some("success")
            {
                return Err("Pull or CI changed before merge; re-observe".into());
            }
            let internal = config.reviewer(&work, Some(base));
            let (external, _) = gh.external(&config.store, &work, number, head, base)?;
            if super::external::combine(internal, external).0 != "pass" {
                return Err("Review changed before merge; re-observe".into());
            }
            if gh.merge_head(number, head)?.is_none() {
                config.remember_rejected(&work)?;
                return Err("Merge rejected; re-observe".into());
            }
            Ok(json!({"ok":true}))
        }
        Some("prepare_install") => {
            config.prepare(
                &work,
                request["merged_commit"]
                    .as_str()
                    .ok_or("Merged commit missing")?,
            )?;
            Ok(json!({"ok":true}))
        }
        Some("confirm_install") => {
            config.confirm(
                &work,
                request["merged_commit"]
                    .as_str()
                    .ok_or("Merged commit missing")?,
            )?;
            Ok(json!({"ok":true}))
        }
        _ => Err("Unknown GitHub provider operation".into()),
    }
}

pub fn run() -> Result<()> {
    let mut bytes = Vec::new();
    std::io::stdin().take(262145).read_to_end(&mut bytes)?;
    if bytes.len() > 262144 {
        return Err("GitHub provider request exceeds limit".into());
    }
    let result = evaluate(&Config::from_env()?, &serde_json::from_slice(&bytes)?)?;
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
