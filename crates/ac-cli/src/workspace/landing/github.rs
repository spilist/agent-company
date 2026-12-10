//! GitHub merge queue transport. The caller must first persist a report mutation fence and
//! keep it until dequeue or merge; enqueue acknowledgement is never evidence of a merge.
use super::{Result, generated};
use serde_json::{Value, json};
use std::{path::Path, process::Command};

pub struct GitHub<'a> {
    pub repository: &'a str,
    pub executable: &'a Path,
}

#[derive(Debug, Clone)]
pub struct RequiredCheck {
    pub context: String,
    pub app: Option<u64>,
}

struct CheckRow {
    context: String,
    app: Option<u64>,
    legacy: bool,
    state: Option<String>,
    conclusion: Option<String>,
}

fn queue_state(
    remote: &Value,
    baseline: Option<Option<&str>>,
    entry_observed: bool,
    merged: Option<&str>,
) -> Result<Option<String>> {
    let events = remote["timelineItems"]["nodes"]
        .as_array()
        .ok_or("Queue removal events missing")?;
    let after = match baseline {
        None | Some(None) => Some(&events[..]),
        Some(Some(id)) => events
            .iter()
            .position(|e| e["id"] == id)
            .map(|index| &events[index + 1..]),
    };
    let removed = after.is_some_and(|events| {
        events.iter().any(|event| {
            event["id"].as_str().is_some_and(|s| !s.is_empty())
                && event["reason"].as_str().is_some_and(|s| !s.is_empty())
        })
    });
    Ok(generated::queue_event_state(&generated::QueueEvents {
        merged: remote["merged"] == true,
        merged_id_known: merged.is_some(),
        current_entry: remote["mergeQueueEntry"]["id"].as_str().is_some(),
        attempted: baseline.is_some(),
        confirmed_entry_observed: entry_observed,
        baseline_known: after.is_some(),
        newer_removal: removed,
        conflicting: remote["mergeable"] == "CONFLICTING",
    }))
}

/// Refuse incomplete configuration: a remote administrator must arrange an active queue,
/// one-entry MERGE groups, required checks and no ruleset bypass before enabling this adapter.
pub fn qualified_policy(rules: &Value, details: &[Value]) -> Option<Vec<RequiredCheck>> {
    let rules = rules.as_array()?;
    let (mut queue_count, mut active, mut no_bypass, mut settings) = (0u64, true, true, false);
    let mut required = Vec::new();
    for rule in rules {
        let kind = rule["type"].as_str()?;
        if kind != "merge_queue" && kind != "required_status_checks" {
            continue;
        }
        let id = rule["ruleset_id"].as_u64()?;
        let source_type = rule["ruleset_source_type"].as_str()?;
        let source = rule["ruleset_source"].as_str()?;
        let detail = details.iter().find(|item| {
            item["id"].as_u64() == Some(id)
                && item["source_type"] == source_type
                && item["source"] == source
        })?;
        active &= detail["enforcement"] == "active";
        no_bypass &= detail["bypass_actors"].as_array()?.is_empty();
        let params = &rule["parameters"];
        if kind == "merge_queue" {
            queue_count += 1;
            settings = generated::queue_settings(
                &Some(params["grouping_strategy"].as_str()?.into()),
                &Some(params["merge_method"].as_str()?.into()),
                Some(params["min_entries_to_merge"].as_u64()?),
                Some(params["max_entries_to_merge"].as_u64()?),
            );
        } else {
            for check in params["required_status_checks"].as_array()? {
                let context = check["context"].as_str()?.trim();
                let app = if check["integration_id"].is_null() {
                    None
                } else {
                    Some(check["integration_id"].as_u64()?)
                };
                required.push(RequiredCheck {
                    context: context.into(),
                    app,
                });
            }
        }
    }
    let checks_valid = !required.is_empty()
        && required
            .iter()
            .all(|r| generated::context_valid(&r.context));
    generated::qualified_policy(true, queue_count, active, no_bypass, settings, checks_valid)
        .then_some(required)
}

/// Confirm every required check against the exact reported merged object. Missing, stale,
/// failed or ambiguous matching rows remain unknown rather than authorizing installation.
pub fn required_checks_pass(required: &[RequiredCheck], checks: &Value, statuses: &Value) -> bool {
    let Some(runs) = checks["check_runs"].as_array() else {
        return false;
    };
    let Some(statuses) = statuses["statuses"].as_array() else {
        return false;
    };
    let mut rows = Vec::new();
    for run in runs {
        let Some(context) = run["name"].as_str() else {
            return false;
        };
        let app = if run["app"].is_null() {
            None
        } else if let Some(id) = run["app"]["id"].as_u64() {
            Some(id)
        } else {
            return false;
        };
        rows.push(CheckRow {
            context: context.into(),
            app,
            legacy: false,
            state: run["status"].as_str().map(str::to_owned),
            conclusion: run["conclusion"].as_str().map(str::to_owned),
        });
    }
    for status in statuses {
        let Some(context) = status["context"].as_str() else {
            return false;
        };
        rows.push(CheckRow {
            context: context.into(),
            app: None,
            legacy: true,
            state: status["state"].as_str().map(str::to_owned),
            conclusion: None,
        });
    }
    let checked: Vec<bool> = required
        .iter()
        .map(|required| {
            let results: Vec<_> = rows
                .iter()
                .map(|row| {
                    generated::row_result(
                        generated::matches_check(
                            &required.context,
                            required.app,
                            &row.context,
                            row.app,
                        ),
                        generated::successful_check(row.legacy, &row.state, &row.conclusion),
                    )
                })
                .collect();
            generated::required_check_passes(&results)
        })
        .collect();
    generated::all_checks_pass(&checked)
}

impl GitHub<'_> {
    fn repo(&self) -> Result<&str> {
        let mut parts = self.repository.split('/');
        let valid = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        };
        if !parts.next().is_some_and(valid)
            || !parts.next().is_some_and(valid)
            || parts.next().is_some()
        {
            return Err("GitHub repository must be OWNER/REPOSITORY".into());
        }
        Ok(self.repository)
    }

    fn request(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let mut command = Command::new(self.executable);
        command.args(["api", "--hostname", "github.com", "--method", method, path]);
        if body.is_some() {
            command.args(["--input", "-"]);
        }
        let input = body
            .map(|value| serde_json::to_vec(&value))
            .transpose()?
            .unwrap_or_default();
        let result: Value = serde_json::from_slice(&super::bounded_nested(
            command,
            &input,
            std::time::Duration::from_secs(15),
        )?)?;
        if result.get("errors").is_some_and(|errors| !errors.is_null()) {
            return Err("GitHub GraphQL returned errors; re-observe remote state".into());
        }
        Ok(result)
    }

    /// Reject pagination ambiguity: incomplete rules cannot establish the queue policy.
    pub fn rules(&self) -> Result<Value> {
        let rules = self.request(
            "GET",
            &format!("repos/{}/rules/branches/main?per_page=100", self.repo()?),
            None,
        )?;
        if rules.as_array().is_none_or(|items| items.len() >= 100) {
            return Err("GitHub branch rules are incomplete or invalid".into());
        }
        Ok(rules)
    }

    pub fn checks(&self, commit: &str) -> Result<Value> {
        if !super::oid(commit) {
            return Err("A full lowercase commit ID is required".into());
        }
        let result = self.request(
            "GET",
            &format!(
                "repos/{}/commits/{commit}/check-runs?per_page=100",
                self.repo()?
            ),
            None,
        )?;
        let runs = result["check_runs"]
            .as_array()
            .ok_or("GitHub omitted check runs")?;
        if result["total_count"].as_u64() != Some(runs.len() as u64) {
            return Err("GitHub check run list is incomplete".into());
        }
        Ok(result)
    }

    pub fn statuses(&self, commit: &str) -> Result<Value> {
        if !super::oid(commit) {
            return Err("A full lowercase commit ID is required".into());
        }
        let result = self.request(
            "GET",
            &format!(
                "repos/{}/commits/{commit}/status?per_page=100",
                self.repo()?
            ),
            None,
        )?;
        let rows = result["statuses"]
            .as_array()
            .ok_or("GitHub omitted commit statuses")?;
        if result["total_count"].as_u64() != Some(rows.len() as u64) {
            return Err("GitHub status list is incomplete".into());
        }
        Ok(result)
    }

    pub fn queue_details(&self, number: u64) -> Result<Value> {
        if number == 0 {
            return Err("Pull request number must be positive".into());
        }
        let (owner, repo) = self.repo()?.split_once('/').ok_or("Invalid repository")?;
        self.request("POST", "graphql", Some(json!({"query":"query($owner:String!,$repo:String!,$number:Int!){repository(owner:$owner,name:$repo){pullRequest(number:$number){id state headRefOid mergeable merged mergeCommit{oid} mergeQueueEntry{id state} timelineItems(last:20,itemTypes:[REMOVED_FROM_MERGE_QUEUE_EVENT]){nodes{... on RemovedFromMergeQueueEvent{id beforeCommit{oid} reason createdAt}}}}}}","variables":{"owner":owner,"repo":repo,"number":number}})))
    }

    pub fn ruleset(&self, source: &str, id: u64) -> Result<Value> {
        if id == 0 {
            return Err("Ruleset ID must be positive".into());
        }
        let path = match source {
            "Repository" => format!("repos/{}/rulesets/{id}", self.repo()?),
            "Organization" => format!(
                "orgs/{}/rulesets/{id}",
                self.repo()?.split_once('/').ok_or("Invalid repository")?.0
            ),
            _ => return Err("Unsupported GitHub ruleset source".into()),
        };
        self.request("GET", &path, None)
    }

    /// Read an already identified pull request. No entry after an uncertain enqueue remains
    /// ambiguous; the controller's durable attempt record must distinguish that case.
    pub fn observe(
        &self,
        pull: &Value,
        report_commit: &str,
        installed: Option<&str>,
        baseline: Option<Option<&str>>,
        entry_observed: bool,
    ) -> Result<Value> {
        if !super::oid(report_commit) {
            return Err("Report commit is invalid".into());
        }
        let number = pull["number"]
            .as_u64()
            .ok_or("Pull request number missing")?;
        let branch_head = pull["head"]["sha"]
            .as_str()
            .filter(|s| super::oid(s))
            .ok_or("Pull head missing")?;
        let base = pull["base"]["sha"]
            .as_str()
            .filter(|s| super::oid(s))
            .ok_or("Pull base missing")?;
        let rules = self.rules()?;
        let mut details = Vec::new();
        for rule in rules.as_array().ok_or("Branch rules missing")? {
            if rule["type"] == "merge_queue" || rule["type"] == "required_status_checks" {
                details.push(
                    self.ruleset(
                        rule["ruleset_source_type"]
                            .as_str()
                            .ok_or("Ruleset source missing")?,
                        rule["ruleset_id"].as_u64().ok_or("Ruleset ID missing")?,
                    )?,
                );
            }
        }
        let policy = qualified_policy(&rules, &details);
        let details = self.queue_details(number)?;
        let remote = &details["data"]["repository"]["pullRequest"];
        let id = remote["id"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or("Queue pull identity missing")?;
        if remote["headRefOid"] != branch_head {
            return Err("Pull head changed during observation".into());
        }
        let merged = remote["mergeCommit"]["oid"]
            .as_str()
            .filter(|s| super::oid(s));
        let queue_state = queue_state(remote, baseline, entry_observed, merged)?;
        let passed = if let (Some(commit), Some(required)) = (merged, &policy) {
            required_checks_pass(required, &self.checks(commit)?, &self.statuses(commit)?)
        } else {
            false
        };
        let installed = installed.filter(|revision| Some(*revision) == merged);
        Ok(
            json!({"mode":"queue","exists":true,"head":branch_head,"base":base,"tested_head":null,"tested_base":null,"tested_merge":null,"ci":null,"conflict":queue_state.as_deref()==Some("failed"),"merged_commit":merged,"installed_commit":installed,"queue_policy_verified":policy.is_some(),"queue_state":queue_state,"merged_commit_checks_verified":passed,"pull_id":id}),
        )
    }

    /// GitHub enforces the exact head; latest-base CI occurs after this operation.
    pub fn enqueue(&self, pull_id: &str, head: &str) -> Result<Value> {
        if pull_id.is_empty() || !super::oid(head) {
            return Err("A pull request node ID and full head ID are required".into());
        }
        self.repo()?;
        let response = self.request("POST", "graphql", Some(json!({"query":"mutation($id:ID!,$head:GitObjectID!){enqueuePullRequest(input:{pullRequestId:$id,expectedHeadOid:$head}){mergeQueueEntry{id}}}","variables":{"id":pull_id,"head":head}})))?;
        if response["data"]["enqueuePullRequest"]["mergeQueueEntry"]["id"]
            .as_str()
            .is_none_or(str::is_empty)
        {
            return Err("GitHub omitted the queue entry; re-observe before retry".into());
        }
        Ok(response)
    }
}

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;
