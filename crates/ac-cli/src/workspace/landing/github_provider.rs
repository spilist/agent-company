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

#[derive(serde::Serialize, serde::Deserialize)]
struct EnqueueAttempt {
    report: String,
    commit: String,
    last_removal: Option<String>,
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    entry_observed: bool,
}

fn queue_details(gh: &GitHub<'_>, pull: &Value) -> Result<Value> {
    gh.queue_details(pull["number"].as_u64().ok_or("Pull number missing")?)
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

    fn enqueue_attempt(&self, work: &Work) -> Result<Option<EnqueueAttempt>> {
        let path = self.store.join("landing-github-enqueue.json");
        if !path.exists() {
            return Ok(None);
        }
        let marker: EnqueueAttempt = serde_json::from_slice(&fs::read(path)?)?;
        if marker.report != work.report {
            return Ok(None);
        }
        if marker.commit != work.commit {
            return Err("Queue attempt marker has a different commit".into());
        }
        if marker.last_removal.as_ref().is_some_and(String::is_empty)
            || marker.entry.as_ref().is_some_and(String::is_empty)
            || (marker.entry_observed && marker.entry.is_none())
        {
            return Err("Queue attempt marker is invalid".into());
        }
        Ok(Some(marker))
    }

    fn save_enqueue_attempt(&self, marker: &EnqueueAttempt) -> Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(&self.store)?;
        write!(tmp, "{}", serde_json::to_string(marker)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.store.join("landing-github-enqueue.json"))?;
        fs::File::open(&self.store)?.sync_all()?;
        Ok(())
    }

    fn record_enqueue_baseline(&self, work: &Work, last_removal: Option<&str>) -> Result<()> {
        if self.enqueue_attempt(work)?.is_some() {
            return Err(
                "Queue attempt already recorded; observe it before any further action".into(),
            );
        }
        self.save_enqueue_attempt(&EnqueueAttempt {
            report: work.report.clone(),
            commit: work.commit.clone(),
            last_removal: last_removal.map(str::to_owned),
            entry: None,
            entry_observed: false,
        })
    }

    fn supervisor_attempted(&self, work: &Work) -> Result<bool> {
        let db = crate::storage::read_database(&self.store.join("journal.sqlite3"))?;
        Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_queue_attempt WHERE task=?1 AND report=?2)",
            rusqlite::params![work.task, work.report],
            |r| r.get(0),
        )?)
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
        github_publish::lookup(
            &config.repo,
            &work.report,
            &work.commit,
            &config.checkout,
            &config.gh,
        )
    };
    match request["operation"].as_str() {
        Some("observe") => {
            let Some(pull) = lookup()? else {
                return Ok(
                    json!({"mode":"queue","exists":false,"head":null,"base":null,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":false,"merged_commit":null,"installed_commit":null}),
                );
            };
            github_publish::confirm_observed(
                &config.store,
                &config.repo,
                &work.report,
                &work.commit,
                &pull,
            )?;
            let installed = config.installed(&work)?;
            let mut attempt = config.enqueue_attempt(&work)?;
            if let Some(marker) = attempt.as_mut()
                && let Some(entry) = marker.entry.as_deref().filter(|_| !marker.entry_observed)
            {
                let details = queue_details(&gh, &pull)?;
                let remote = &details["data"]["repository"]["pullRequest"];
                if remote["headRefOid"] == work.commit && remote["mergeQueueEntry"]["id"] == entry {
                    let events = remote["timelineItems"]["nodes"]
                        .as_array()
                        .ok_or("Queue removal history missing")?;
                    marker.last_removal = match events.last() {
                        None => None,
                        Some(event) => Some(
                            event["id"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .ok_or("Queue removal event ID missing")?
                                .into(),
                        ),
                    };
                    marker.entry_observed = true;
                    config.save_enqueue_attempt(marker)?;
                }
            }
            let attempted = attempt.is_some() || config.supervisor_attempted(&work)?;
            let baseline = if attempted {
                Some(attempt.as_ref().and_then(|m| m.last_removal.as_deref()))
            } else {
                None
            };
            let mut observation = gh.observe(
                &pull,
                &work.commit,
                installed.as_deref(),
                baseline,
                attempt.as_ref().is_some_and(|m| m.entry_observed),
            )?;
            if let Some(merged) = observation["merged_commit"].as_str().map(str::to_owned) {
                if let Some(tree) = config.verified_tree(&work, &merged)? {
                    observation["checkout"] = json!(tree);
                }
                if installed.as_deref() == Some(&merged)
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
        Some("enqueue") => {
            config.fenced(&work, &work.commit)?;
            if request["expected_head"] != work.commit {
                return Err("Enqueue head does not match the report".into());
            }
            let pull = lookup()?.ok_or("Pull request missing")?;
            let observed = gh.observe(&pull, &work.commit, None, None, false)?;
            if observed["queue_policy_verified"] != true
                || observed["head"] != work.commit
                || observed["queue_state"] != "unqueued"
            {
                return Err("Queue policy or head is not qualified for enqueue".into());
            }
            let id = observed["pull_id"]
                .as_str()
                .ok_or("Pull identity missing")?;
            let details = queue_details(&gh, &pull)?;
            let remote = &details["data"]["repository"]["pullRequest"];
            if remote["id"] != id
                || remote["headRefOid"] != work.commit
                || !remote["mergeQueueEntry"].is_null()
                || remote["merged"] != false
            {
                return Err("Queue state changed before enqueue".into());
            }
            let events = remote["timelineItems"]["nodes"]
                .as_array()
                .ok_or("Queue removal history missing")?;
            let last = match events.last() {
                None => None,
                Some(event) => Some(
                    event["id"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .ok_or("Queue removal event ID missing")?,
                ),
            };
            config.record_enqueue_baseline(&work, last)?;
            let result = gh.enqueue(id, &work.commit)?;
            let entry = result["data"]["enqueuePullRequest"]["mergeQueueEntry"]["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Queue entry ID missing")?;
            let mut marker = config
                .enqueue_attempt(&work)?
                .ok_or("Queue attempt marker disappeared")?;
            marker.entry = Some(entry.into());
            config.save_enqueue_attempt(&marker)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enqueue_baseline_is_durable_and_never_blindly_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            repo: "owner/repo".into(),
            checkout: dir.path().into(),
            store: dir.path().into(),
            gh: "gh".into(),
            git: "git".into(),
        };
        let work = Work {
            task: "task".into(),
            report: "report".into(),
            commit: "1".repeat(40),
        };
        assert!(config.enqueue_attempt(&work).unwrap().is_none());
        config
            .record_enqueue_baseline(&work, Some("old-event"))
            .unwrap();
        let marker = config.enqueue_attempt(&work).unwrap().unwrap();
        assert_eq!(marker.last_removal.as_deref(), Some("old-event"));
        assert!(marker.entry.is_none() && !marker.entry_observed);
        assert!(config.record_enqueue_baseline(&work, None).is_err());
        let changed = Work {
            commit: "2".repeat(40),
            ..work
        };
        assert!(config.enqueue_attempt(&changed).is_err());
    }
}
