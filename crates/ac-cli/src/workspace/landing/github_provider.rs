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
        })
    }

    /// Recheck the report and repository binding at the adapter boundary. The supervisor keeps
    /// its transaction or durable effect fence while invoking side effects.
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

    fn review_of(&self, work: &Work) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        let db = crate::storage::read_database(&self.store.join("journal.sqlite3"))?;
        let doc: Option<String> = db
            .query_row(
                "SELECT document FROM tasks WHERE id=?1",
                [&work.task],
                |r| r.get(0),
            )
            .optional()?;
        let Some(doc) = doc else {
            return Ok(None);
        };
        let task: Value = serde_json::from_str(&doc)?;
        let Some(item) = task["reports"]
            .as_array()
            .and_then(|rs| rs.iter().find(|r| r["id"] == work.report))
        else {
            return Ok(None);
        };
        let Some(evidence) = item["evidence"].as_array() else {
            return Ok(None);
        };
        if evidence.is_empty() {
            return Ok(None);
        }
        let blocked = evidence.iter().any(|entry| {
            entry["observation"].as_str().is_some_and(|text| {
                let low = text.to_ascii_lowercase();
                low.contains("will ")
                    || low.contains("plan to")
                    || low.contains("intended")
                    || text.contains("의도")
                    || text.contains("할 예정")
            })
        });
        Ok(Some(if blocked { "blocker" } else { "pass" }.into()))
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
        let mut command = Command::new("make");
        command
            .current_dir(&tree)
            .args(["tools-share", "web-share"]);
        super::bounded_nested(command, &[], Duration::from_secs(15))?;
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

fn evaluate(config: &Config, request: &Value) -> Result<Value> {
    let work: Work = serde_json::from_value(request["work"].clone())?;
    crate::journal::store::validate_key(&work.task)?;
    crate::journal::store::validate_key(&work.report)?;
    if !super::oid(&work.commit) {
        return Err("Report commit is invalid".into());
    }
    config.validate_work(&work)?;
    let gh = GitHub {
        repository: &config.repo,
        executable: &config.gh,
    };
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
            let review = config.review_of(&work)?;
            let Some(pull) = lookup()? else {
                return Ok(
                    json!({"mode":"sha","exists":false,"head":null,"base":null,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":false,"merged_commit":null,"installed_commit":null,"main_ci":main_ci,"main_head":main_head,"run_id":null,"failed_jobs":[],"already_failing":false,"review":review}),
                );
            };
            github_publish::confirm_observed(
                &config.store,
                &config.repo,
                &work.report,
                &work.commit,
                &pull,
            )?;
            let (_, remote) = gh.refresh_pull(&pull)?;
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
                    // The bare observation of a removed report has no durable effect;
                    // refuse so the caller can reconcile instead of installing it.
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
            let already = ci.as_deref() == Some("failure")
                && !failed_jobs.is_empty()
                && failed_jobs.iter().all(|job| main_jobs.contains(job));
            let installed = config.installed(&work)?;
            let tested_merge = merged.unwrap_or(head);
            let conflict = remote["mergeable"] == false
                || remote["mergeable_state"] == "dirty"
                || config.rejected(&work)?;
            let mut observation = json!({"mode":"sha","exists":true,"head":head,"base":base,"tested_head":head,"tested_base":base,"tested_merge":tested_merge,"ci":ci,"conflict":conflict,"merged_commit":merged,"installed_commit":installed.as_deref().filter(|v| Some(*v) == merged),"main_ci":main_ci,"main_head":main_head,"run_id":run_id,"failed_jobs":failed_jobs,"already_failing":already,"review":review});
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
