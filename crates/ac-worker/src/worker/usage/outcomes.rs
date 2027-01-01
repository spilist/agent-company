//! Acceptance dates come from the journal. A completed landing confirms
//! installation of that report, but does not date it or classify a user benefit.
use super::{Connection, Path, Result, Value, json, rules, storage};
use crate::{journal::oid, task_time::timestamp};
use std::collections::{HashMap, HashSet};

pub type Installed = HashMap<(String, String), (String, bool)>;
pub type Installs = fn(&Connection) -> Result<Installed>;

pub(super) fn read(root: &Path, installs: Installs, since: u64, now: u64) -> Result<Vec<Value>> {
    #[cfg(test)]
    super::test_hooks::observe(root, "outcomes::read");
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    if !has_window_outcome(&db, since, now)? {
        return Ok(Vec::new());
    }
    let mains = crate::lifecycle::Mains::read(&db)?;
    outcomes_active(&db, &mains, &installs(&db)?, since, now)
}

fn consumer_evidence(assessment: &Value) -> (bool, Option<String>) {
    let mut confirmed = false;
    let mut named = None;
    for entry in assessment["evidence"].as_array().into_iter().flatten() {
        let reference = entry["reference"].as_str().unwrap_or_default().trim();
        let observation = entry["observation"].as_str().unwrap_or_default().trim();
        if reference.is_empty() || observation.is_empty() {
            continue;
        }
        confirmed = true;
        if let Some(name) = reference.strip_prefix("ac:product:") {
            let name = name.trim();
            if !name.is_empty() {
                named = Some(name.to_owned());
            }
        }
    }
    (confirmed, named)
}

fn load_passing_gates(db: &Connection) -> Result<HashSet<String>> {
    let mut stmt =
        db.prepare("SELECT DISTINCT report FROM workspace_report_gates WHERE status='pass'")?;
    let mut rows = stmt.query([])?;
    let mut gates = HashSet::new();
    while let Some(row) = rows.next()? {
        if let Some(report) = row.get::<_, Option<String>>(0)? {
            gates.insert(report);
        }
    }
    Ok(gates)
}

fn has_window_outcome(db: &Connection, since: u64, now: u64) -> Result<bool> {
    let mut stmt = db.prepare(
        "SELECT document->>'$.assessments[#-1].recorded_at' FROM tasks WHERE document->>'$.state.phase'='accepted'",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if let Some(instant) = row
            .get::<_, Option<String>>(0)?
            .as_deref()
            .and_then(timestamp)
            && let Ok(at) = u64::try_from(instant.unix_timestamp_nanos() / 1_000_000)
            && at >= since
            && at <= now
        {
            return Ok(true);
        }
    }
    Ok(false)
}

struct OutcomeFacts {
    instant: time::OffsetDateTime,
    row_id: String,
    id: String,
    at: u64,
    product: String,
    commit: String,
    head: String,
    named: Option<String>,
    accepted: bool,
    linked: bool,
    installed: bool,
    reviewed: bool,
    passed: bool,
    consumer_confirmed: bool,
    rejections: usize,
}

struct OutcomeProjector<'a> {
    db: &'a Connection,
    mains: &'a crate::lifecycle::Mains,
    installs: &'a Installed,
    passing_gates: HashSet<String>,
    task_repos: crate::repositories::TaskRepositories,
}

impl OutcomeProjector<'_> {
    fn project(
        &mut self,
        instant: time::OffsetDateTime,
        at: u64,
        row_id: String,
        raw: String,
    ) -> Result<Option<OutcomeFacts>> {
        let task: Value = serde_json::from_str(&raw)?;
        drop(raw);
        let assessments = task["assessments"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let Some(a) = assessments.last().filter(|a| a["verdict"] == "accept") else {
            return Ok(None);
        };
        let id = task["id"].as_str().ok_or("missing task")?.to_owned();
        let report = a["report"].as_str().unwrap_or_default();
        let r = task["reports"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["id"] == report)
            .unwrap_or(&Value::Null);
        let revision = task["revisions"]
            .as_array()
            .and_then(|revs| revs.last())
            .unwrap_or(&Value::Null);
        let accepted = a["consumer"].as_str().is_some_and(|judge| {
            self.mains
                .seated(judge, revision["consumer"].as_str().unwrap_or_default())
        });
        let commit = r["commit"].as_str().unwrap_or_default();
        let linked = task["latest_report"] == report && oid(commit);
        let landing = self.installs.get(&(id.clone(), report.to_owned()));
        let installed = landing.is_some() && linked;
        let reviewed = landing.is_some_and(|(head, receipt)| *receipt && oid(head));
        let head = landing.map_or("", |(h, _)| h).to_owned();
        let passed = self.passing_gates.contains(report);
        let product = self.task_repos.resolve(self.db, &task)?;
        let (consumer_confirmed, named) = consumer_evidence(a);
        let rejections = assessments
            .iter()
            .filter(|a| a["verdict"] == "reject")
            .count();
        Ok(Some(OutcomeFacts {
            instant,
            row_id,
            id,
            at,
            product,
            commit: commit.to_owned(),
            head,
            named,
            accepted,
            linked,
            installed,
            reviewed,
            passed,
            consumer_confirmed,
            rejections,
        }))
    }
}

#[cfg(test)]
fn outcomes(
    db: &Connection,
    mains: &crate::lifecycle::Mains,
    installs: &Installed,
    since: u64,
    now: u64,
) -> Result<Vec<Value>> {
    if !has_window_outcome(db, since, now)? {
        return Ok(Vec::new());
    }
    outcomes_active(db, mains, installs, since, now)
}

fn outcomes_active(
    db: &Connection,
    mains: &crate::lifecycle::Mains,
    installs: &Installed,
    since: u64,
    now: u64,
) -> Result<Vec<Value>> {
    let mut projector = OutcomeProjector {
        db,
        mains,
        installs,
        passing_gates: load_passing_gates(db)?,
        task_repos: crate::repositories::TaskRepositories::new(),
    };
    let mut stmt = db.prepare(
        "SELECT id,document->>'$.assessments[#-1].recorded_at',document FROM tasks WHERE document->>'$.state.phase'='accepted'",
    )?;
    let mut rows = stmt.query([])?;
    let mut facts = Vec::new();
    while let Some(row) = rows.next()? {
        let Some(instant) = row
            .get::<_, Option<String>>(1)?
            .as_deref()
            .and_then(timestamp)
        else {
            continue;
        };
        let Ok(at) = u64::try_from(instant.unix_timestamp_nanos() / 1_000_000) else {
            continue;
        };
        if at > now {
            continue;
        }
        let row_id: String = row.get(0)?;
        let raw: String = row.get(2)?;
        if let Some(fact) = projector.project(instant, at, row_id, raw)? {
            facts.push(fact);
        }
    }
    drop(rows);
    drop(stmt);
    facts.sort_unstable_by(|a, b| (&a.instant, &a.row_id).cmp(&(&b.instant, &b.row_id)));
    let mut deliveries: HashMap<(String, String), String> = HashMap::new();
    let mut names: HashMap<(String, String), String> = HashMap::new();
    let mut results = Vec::new();
    for fact in facts {
        let commit_key = (fact.product.clone(), fact.commit);
        let head_key = (fact.product.clone(), fact.head);
        let name_key = fact.named.map(|name| (fact.product.clone(), name));
        let duplicate_of = deliveries
            .get(&commit_key)
            .or_else(|| deliveries.get(&head_key))
            .or_else(|| name_key.as_ref().and_then(|key| names.get(key)))
            .cloned();
        let unique = duplicate_of.is_none();
        let known_product = fact.product != "unknown";
        let qualifies = |unique| {
            rules::verified_change(
                known_product,
                fact.accepted,
                fact.linked,
                fact.reviewed,
                fact.passed,
                fact.consumer_confirmed,
                unique,
            )
        };
        let counted = qualifies(unique);
        let named_change = rules::named_change(counted, name_key.is_some());
        if qualifies(true) {
            let owner = duplicate_of.as_deref().unwrap_or(&fact.id);
            deliveries
                .entry(commit_key)
                .or_insert_with(|| owner.to_owned());
            deliveries
                .entry(head_key)
                .or_insert_with(|| owner.to_owned());
            if let Some(key) = name_key {
                names.entry(key).or_insert_with(|| owner.to_owned());
            }
        }
        let reason = if counted {
            None
        } else if !fact.accepted {
            Some("consumer_not_seated")
        } else if !fact.linked {
            Some("report_not_linked")
        } else if !fact.installed {
            Some("not_installed")
        } else if !fact.reviewed {
            Some("review_unconfirmed")
        } else if !fact.passed {
            Some("gate_not_passed")
        } else if !known_product {
            Some("product_unknown")
        } else if !fact.consumer_confirmed {
            Some("consumer_evidence_missing")
        } else {
            Some("duplicate_change")
        };
        if fact.at >= since {
            results.push(json!({
                "task":fact.id,"product":fact.product,"at":fact.at,"counted":counted,
                "installed":fact.installed,"reviewed":fact.reviewed,"passed":fact.passed,
                "evidence":fact.consumer_confirmed,"named":named_change,
                "reason":reason,"duplicate_of":duplicate_of,
                "rejections":fact.rejections
            }));
        }
    }
    results.reverse();
    Ok(results)
}

#[cfg(test)]
#[path = "outcomes_tests.rs"]
mod tests;
