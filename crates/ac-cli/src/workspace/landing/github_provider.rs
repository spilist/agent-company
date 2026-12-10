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
struct Round {
    report: String,
    original: String,
    head: String,
    base: String,
    state: String,
    updated_head: Option<String>,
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

    fn round(&self, work: &Work) -> Result<Option<Round>> {
        let path = self.store.join("landing-github-round.json");
        if !path.exists() {
            return Ok(None);
        }
        let round: Round = serde_json::from_slice(&fs::read(path)?)?;
        if round.report != work.report {
            return Ok(None);
        }
        if round.original != work.commit
            || !super::oid(&round.head)
            || !super::oid(&round.base)
            || round
                .updated_head
                .as_deref()
                .is_some_and(|v| !super::oid(v))
            || !matches!(
                round.state.as_str(),
                "pending" | "updated" | "rejected" | "merging"
            )
        {
            return Err("Invalid GitHub landing round".into());
        }
        Ok(Some(round))
    }

    fn save_round(&self, round: &Round) -> Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(&self.store)?;
        write!(tmp, "{}", serde_json::to_string(round)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.store.join("landing-github-round.json"))?;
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
            let Some(pull) = lookup()? else {
                return Ok(
                    json!({"mode":"sha","exists":false,"head":null,"base":null,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":false,"merged_commit":null,"installed_commit":null}),
                );
            };
            github_publish::confirm_observed(
                &config.store,
                &config.repo,
                &work.report,
                &work.commit,
                &pull,
            )?;
            let number = pull["number"].as_u64().ok_or("Pull number missing")?;
            let remote = gh.pull(number)?;
            let head = remote["head"]["sha"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Pull head missing")?;
            let base = remote["base"]["sha"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Pull base missing")?;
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
            let mut round = config.round(&work)?;
            if let Some(r) = round.as_mut() {
                if r.state == "pending" && (r.base != base || r.head != head) {
                    if r.base == base
                        && gh.is_update_commit(&r.head, base, head)?
                        && gh.contains(base, head)?
                    {
                        r.updated_head = Some(head.into());
                    } else {
                        // A different head or base starts another update round.
                        r.updated_head = Some(r.head.clone());
                    }
                    r.state = "updated".into();
                    config.save_round(r)?;
                } else if r.state == "pending" && gh.contains(base, head)? {
                    r.state = "updated".into();
                    r.updated_head = Some(head.into());
                    config.save_round(r)?;
                }
            }
            if let Some(merged) = merged {
                let authorized = round.as_ref().is_some_and(|r| {
                    r.state == "merging" && r.updated_head.as_deref() == Some(head)
                });
                if !authorized || !gh.contains(head, merged)? {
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
            let current = round
                .as_ref()
                .is_some_and(|r| r.base == base && r.updated_head.as_deref() == Some(head));
            let updated = round
                .as_ref()
                .is_some_and(|r| matches!(r.state.as_str(), "updated" | "merging"));
            let updating = round
                .as_ref()
                .is_some_and(|r| r.state == "pending" && r.base == base && r.head == head);
            let rejected = round
                .as_ref()
                .is_some_and(|r| r.state == "rejected" && r.base == base && r.head == head);
            let merging = round.as_ref().is_some_and(|r| r.state == "merging") && merged.is_none();
            let ci = if current && updated {
                gh.workflow_ci(head)?
            } else {
                None
            };
            let installed = config.installed(&work)?;
            let mut observation = json!({"mode":"sha","exists":true,"head":head,"base":base,
                "tested_head":round.as_ref().and_then(|r| r.updated_head.as_deref()),
                "tested_base":round.as_ref().filter(|r| r.updated_head.is_some()).map(|r| r.base.as_str()),
                "tested_merge":round.as_ref().and_then(|r| r.updated_head.as_deref()),
                "ci":ci,"conflict":remote["mergeable"] == false || remote["mergeable_state"] == "dirty",
                "updated":updated,"updating":updating,"update_rejected":rejected,"merging":merging,
                "merged_commit":merged,"installed_commit":installed.as_deref().filter(|v| Some(*v) == merged)});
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
        Some("update") => {
            let pull = lookup()?.ok_or("Pull request missing")?;
            let number = pull["number"].as_u64().ok_or("Pull number missing")?;
            let remote = gh.pull(number)?;
            let head = remote["head"]["sha"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Pull head missing")?;
            let base = remote["base"]["sha"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Pull base missing")?;
            if request["expected_head"] != head
                || request["expected_base"] != base
                || remote["merged"] == true
            {
                return Err("Pull changed before update; re-observe".into());
            }
            let mut round = Round {
                report: work.report.clone(),
                original: work.commit.clone(),
                head: head.into(),
                base: base.into(),
                state: "pending".into(),
                updated_head: None,
            };
            if gh.contains(base, head)? {
                round.state = "updated".into();
                round.updated_head = Some(head.into());
                config.save_round(&round)?;
            } else {
                config.save_round(&round)?;
                if !gh.update_branch(number, head)? {
                    round.state = "rejected".into();
                    config.save_round(&round)?;
                }
            }
            Ok(json!({"ok":true}))
        }
        Some("merge") => {
            let pull = lookup()?.ok_or("Pull request missing")?;
            let number = pull["number"].as_u64().ok_or("Pull number missing")?;
            let remote = gh.pull(number)?;
            let head = remote["head"]["sha"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Pull head missing")?;
            let base = remote["base"]["sha"]
                .as_str()
                .filter(|v| super::oid(v))
                .ok_or("Pull base missing")?;
            config.fenced(&work, head)?;
            let mut round = config.round(&work)?.ok_or("Missing update round")?;
            if round.state != "updated"
                || round.updated_head.as_deref() != Some(head)
                || round.base != base
                || request["expected_head"] != head
                || request["expected_base"] != base
                || remote["merged"] == true
                || !gh.contains(base, head)?
                || gh.workflow_ci(head)?.as_deref() != Some("success")
            {
                return Err("Pull or CI changed before merge; re-observe".into());
            }
            round.state = "merging".into();
            config.save_round(&round)?;
            if gh.merge_head(number, head)?.is_none() {
                // A definitive rejection had no merge effect. Changed heads or bases start
                // another update round; an unchanged rejected round requests repair.
                round.state = "rejected".into();
                round.head = head.into();
                config.save_round(&round)?;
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
