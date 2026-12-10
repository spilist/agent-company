//! GitHub transport for exact-head branch updates, CI observations and conditional merges.
use super::Result;
use serde_json::{Value, json};
use std::{path::Path, process::Command};

pub struct GitHub<'a> {
    pub repository: &'a str,
    pub executable: &'a Path,
}

impl GitHub<'_> {
    fn repo(&self) -> Result<&str> {
        super::github_publish::repository(self.repository)?;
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

    /// Read the current PR and require full object IDs before making decisions.
    pub fn pull(&self, number: u64) -> Result<Value> {
        if number == 0 {
            return Err("Pull request number must be positive".into());
        }
        self.request(
            "GET",
            &format!("repos/{}/pulls/{number}", self.repo()?),
            None,
        )
    }

    /// Refresh a discovered pull by number before evaluating its current revisions.
    pub fn refresh_pull(&self, pull: &Value) -> Result<(u64, Value)> {
        let number = pull["number"].as_u64().ok_or("Pull number missing")?;
        Ok((number, self.pull(number)?))
    }

    /// GitHub compare reports ahead or identical only when base is an ancestor of head.
    pub fn contains(&self, base: &str, head: &str) -> Result<bool> {
        if !super::oid(base) || !super::oid(head) {
            return Err("Invalid compare object ID".into());
        }
        if base == head {
            return Ok(true);
        }
        let value = self.request(
            "GET",
            &format!("repos/{}/compare/{base}...{head}", self.repo()?),
            None,
        )?;
        match value["status"].as_str() {
            Some("ahead" | "identical") => Ok(true),
            Some("behind" | "diverged") => Ok(false),
            _ => Err("GitHub compare status is unknown".into()),
        }
    }

    /// Recognize the merge commit produced by update-branch for this exact round.
    pub fn is_update_commit(&self, old: &str, base: &str, head: &str) -> Result<bool> {
        if !super::oid(old) || !super::oid(base) || !super::oid(head) {
            return Err("Invalid update commit".into());
        }
        let value = self.request(
            "GET",
            &format!("repos/{}/commits/{head}", self.repo()?),
            None,
        )?;
        let parents = value["parents"]
            .as_array()
            .ok_or("Commit parents missing")?;
        Ok(parents.len() == 2 && parents[0]["sha"] == old && parents[1]["sha"] == base)
    }

    /// Inspect only workflow runs for this exact head. Missing or incomplete runs wait.
    pub fn workflow_ci(&self, head: &str) -> Result<Option<String>> {
        if !super::oid(head) {
            return Err("Invalid CI head".into());
        }
        let mut command = Command::new(self.executable);
        command.args([
            "run",
            "list",
            "--repo",
            self.repo()?,
            "--limit",
            "100",
            "--commit",
            head,
            "--json",
            "headSha,status,conclusion,databaseId,workflowDatabaseId",
        ]);
        let value: Value = serde_json::from_slice(&super::bounded_nested(
            command,
            &[],
            std::time::Duration::from_secs(15),
        )?)?;
        let runs = value.as_array().ok_or("GitHub run list is invalid")?;
        if runs.len() >= 100 {
            return Ok(None);
        }
        let mut latest = std::collections::HashMap::new();
        for run in runs {
            if run["headSha"] != head {
                continue;
            }
            let workflow = run["workflowDatabaseId"]
                .as_u64()
                .ok_or("Workflow ID missing")?;
            let id = run["databaseId"].as_u64().ok_or("Run ID missing")?;
            if latest.get(&workflow).is_none_or(|(prior, _)| id > *prior) {
                latest.insert(workflow, (id, run));
            }
        }
        let found = !latest.is_empty();
        let mut pending = false;
        let mut failed = false;
        for (_, run) in latest.values() {
            if run["status"] != "completed" {
                pending = true;
                continue;
            }
            match run["conclusion"].as_str() {
                Some("success") => (),
                Some(
                    "failure" | "cancelled" | "timed_out" | "action_required" | "startup_failure"
                    | "stale",
                ) => failed = true,
                _ => pending = true,
            }
        }
        Ok(if failed {
            Some("failure".into())
        } else if !found || pending {
            Some("pending".into())
        } else {
            Some("success".into())
        })
    }

    /// Mutation failures are only definitive when GitHub returned a known rejection status.
    /// A timeout, truncated output or other transport error leaves the outcome unknown.
    fn mutation(&self, path: &str, body: Value, reject_405: bool) -> Result<Option<Value>> {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("\"$@\" 2>&1; code=$?; printf '\\n__AC_EXIT_%s' \"$code\"")
            .arg("ac-gh")
            .arg(self.executable)
            .args([
                "api",
                "--hostname",
                "github.com",
                "--method",
                "PUT",
                path,
                "--input",
                "-",
            ]);
        let output = super::bounded_nested(
            command,
            &serde_json::to_vec(&body)?,
            std::time::Duration::from_secs(15),
        )?;
        let output = String::from_utf8(output)?;
        let (body, exit) = output
            .rsplit_once("\n__AC_EXIT_")
            .ok_or("GitHub mutation result unknown")?;
        if exit == "0" {
            return Ok(Some(serde_json::from_str(body)?));
        }
        if body.contains("(HTTP 409)")
            || body.contains("(HTTP 422)")
            || (reject_405 && body.contains("(HTTP 405)"))
        {
            return Ok(None);
        }
        Err("GitHub mutation outcome unknown; retain pending marker".into())
    }

    /// Explicit 409/422 responses establish that the branch update was rejected.
    pub fn update_branch(&self, number: u64, head: &str) -> Result<bool> {
        if number == 0 || !super::oid(head) {
            return Err("Invalid update request".into());
        }
        let path = format!("repos/{}/pulls/{number}/update-branch", self.repo()?);
        Ok(self
            .mutation(&path, json!({"expected_head_sha":head}), false)?
            .is_some())
    }

    /// None is a confirmed rejection; Err is an uncertain outcome and must keep the fence.
    pub fn merge_head(&self, number: u64, head: &str) -> Result<Option<String>> {
        if number == 0 || !super::oid(head) {
            return Err("Invalid merge request".into());
        }
        let path = format!("repos/{}/pulls/{number}/merge", self.repo()?);
        let Some(response) =
            self.mutation(&path, json!({"sha":head,"merge_method":"merge"}), true)?
        else {
            return Ok(None);
        };
        if response["merged"] != true {
            return Err("GitHub did not confirm merge".into());
        }
        Ok(Some(
            response["sha"]
                .as_str()
                .filter(|s| super::oid(s))
                .ok_or("Merged SHA missing")?
                .into(),
        ))
    }
}

#[cfg(test)]
#[path = "github_tests.rs"]
mod tests;
