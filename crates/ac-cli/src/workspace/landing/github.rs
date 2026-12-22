//! GitHub transport for exact-head merges, CI observations and reruns.
use super::Result;
use serde_json::{Value, json};
use std::{path::Path, process::Command};

const ISSUE_FIELDS: &str =
    "{number, state, closed_at} + (if .pull_request then {pull_request} else {} end)";
const COMMENT_FIELDS: &str = "map({id, body, updated_at, html_url, user: {login: .user.login}})";
const MAX_COMMENT_CHARACTERS: usize = 65536;
const MAX_JSON_BYTES_PER_CHARACTER: usize = 6;
const COMMENT_FIELD_BYTES: usize = 1024;
const COMMENT_BYTES: usize =
    MAX_COMMENT_CHARACTERS * MAX_JSON_BYTES_PER_CHARACTER + COMMENT_FIELD_BYTES;
const COMMENT_PAGE_BYTES: usize = 100 * COMMENT_BYTES;

pub struct GitHub<'a> {
    pub repository: &'a str,
    pub executable: &'a Path,
}

impl GitHub<'_> {
    fn repo(&self) -> Result<&str> {
        super::github_publish::repository(self.repository)?;
        Ok(self.repository)
    }

    pub(super) fn projected(&self, path: &str, filter: &str, limit: usize) -> Result<Value> {
        let mut command = Command::new(self.executable);
        command.args([
            "api",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            path,
            "--jq",
            filter,
        ]);
        Ok(serde_json::from_slice(&super::bounded_nested_limit(
            command,
            &[],
            std::time::Duration::from_secs(15),
            limit,
        )?)?)
    }

    pub(super) fn request(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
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

    pub(super) fn list(&self, args: &[&str]) -> Result<Vec<Value>> {
        let mut command = Command::new(self.executable);
        command.args(args);
        let value: Value = serde_json::from_slice(&super::bounded_nested(
            command,
            &[],
            std::time::Duration::from_secs(15),
        )?)?;
        value
            .as_array()
            .cloned()
            .ok_or("Invalid GitHub list".into())
    }

    pub(super) fn file_names(&self, number: u64, page: u64) -> Result<Vec<Value>> {
        let path = format!(
            "repos/{}/pulls/{number}/files?per_page=100&page={page}",
            self.repo()?
        );
        self.list(&[
            "api",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            &path,
            "--jq",
            "map({filename, previous_filename, status})",
        ])
    }

    pub fn issue(&self, number: u64) -> Result<Value> {
        if number == 0 {
            return Err("Issue number must be positive".into());
        }
        let issue = self.projected(
            &format!("repos/{}/issues/{number}", self.repo()?),
            ISSUE_FIELDS,
            super::bounded::OUTPUT_LIMIT,
        )?;
        crate::issues::ordinary_issue(&issue)?;
        Ok(issue)
    }

    /// Issue comments in chronological order; pagination follows `per_page=100`.
    /// A caller that needs the external review treats Err as unknown (never pass)
    /// and never caches unknown.
    pub fn issue_comments(&self, number: u64) -> Result<Vec<Value>> {
        self.issue_comments_to(number, 5)
    }

    pub fn issue_comments_to(&self, number: u64, max_pages: u32) -> Result<Vec<Value>> {
        if number == 0 {
            return Err("Issue number must be positive".into());
        }
        let mut all = Vec::new();
        for page in 1..=max_pages.saturating_add(1) {
            let path = format!(
                "repos/{}/issues/{number}/comments?per_page=100&page={page}",
                self.repo()?
            );
            let Value::Array(items) = self.projected(&path, COMMENT_FIELDS, COMMENT_PAGE_BYTES)?
            else {
                return Err("GitHub issue comments are invalid".into());
            };
            if page > max_pages {
                if items.is_empty() {
                    return Ok(all);
                }
                break;
            }
            let n = items.len();
            all.extend(items);
            if n < 100 {
                return Ok(all);
            }
        }
        Err(if max_pages == 5 {
            "GitHub issue comments listing is incomplete".into()
        } else {
            "GitHub issue comments exceed watch bound".into()
        })
    }

    pub(super) fn external(
        &self,
        root: &Path,
        work: &super::Work,
        number: u64,
        head: &str,
        base: &str,
    ) -> Result<((String, String), Option<String>)> {
        let Ok(receipt) = super::external::collect(self, number, head, base) else {
            return Ok((("unknown".into(), "외부 검토 없음".into()), None));
        };
        let view = super::evidence::task_comments(root, &work.task)?;
        let decision = receipt.verdict(&view, &work.task, &work.report);
        let request = (decision.0 == "unknown").then(|| decision.1.clone());
        Ok((decision, request))
    }

    pub fn jobs(&self, run_id: &str) -> Vec<String> {
        if run_id.is_empty() {
            return Vec::new();
        }
        let mut command = Command::new(self.executable);
        command.args([
            "run",
            "view",
            run_id,
            "--repo",
            self.repository,
            "--json",
            "jobs",
        ]);
        let Ok(bytes) = super::bounded_nested(command, &[], std::time::Duration::from_secs(15))
        else {
            return Vec::new();
        };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            return Vec::new();
        };
        value["jobs"]
            .as_array()
            .map(|jobs| {
                jobs.iter()
                    .filter(|job| job["conclusion"] == "failure")
                    .filter_map(|job| job["name"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// CI for the exact head with failing run identity and job names.
    pub fn detail(&self, head: &str) -> Result<(Option<String>, Option<String>, Vec<String>)> {
        if !super::oid(head) {
            return Err("Invalid CI head".into());
        }
        let runs = self.list(&[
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
        ])?;
        if runs.len() >= 100 {
            return Ok((None, None, Vec::new()));
        }
        let mut latest: std::collections::HashMap<u64, (u64, &Value)> =
            std::collections::HashMap::new();
        for run in &runs {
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
        let mut infra: Option<(u64, &str)> = None;
        let mut test: Option<u64> = None;
        for (_, run) in latest.values() {
            if run["status"] != "completed" {
                pending = true;
                continue;
            }
            let id = run["databaseId"].as_u64().unwrap_or(0);
            match run["conclusion"].as_str() {
                Some("success") => (),
                Some(c @ ("cancelled" | "startup_failure" | "timed_out")) => {
                    if infra.as_ref().is_none_or(|(prior, _)| id > *prior) {
                        infra = Some((id, c));
                    }
                }
                Some("failure" | "action_required" | "stale") => {
                    if test.as_ref().is_none_or(|prior| id > *prior) {
                        test = Some(id);
                    }
                }
                _ => pending = true,
            }
        }
        if let Some((id, conclusion)) = infra {
            let id_s = id.to_string();
            return Ok((
                Some(conclusion.into()),
                Some(id_s.clone()),
                self.jobs(&id_s),
            ));
        }
        if let Some(id) = test {
            let id_s = id.to_string();
            return Ok((Some("failure".into()), Some(id_s.clone()), self.jobs(&id_s)));
        }
        Ok(if !found || pending {
            (Some("pending".into()), None, Vec::new())
        } else {
            (Some("success".into()), None, Vec::new())
        })
    }

    #[allow(dead_code)]
    pub fn workflow_ci(&self, head: &str) -> Result<Option<String>> {
        Ok(self.detail(head)?.0)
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

    /// Last on-main push conclusion, its head and run for the red-main wait.
    pub fn main_state(&self) -> Result<(Option<String>, Option<String>, Option<String>)> {
        let runs = self.list(&[
            "run",
            "list",
            "--repo",
            self.repo()?,
            "--branch",
            "main",
            "--event",
            "push",
            "--limit",
            "20",
            "--json",
            "headSha,status,conclusion,databaseId",
        ])?;
        let Some(run) = runs.first() else {
            return Ok((None, None, None));
        };
        let head = run["headSha"]
            .as_str()
            .filter(|s| super::oid(s))
            .map(str::to_owned);
        let run_id = run["databaseId"].as_u64().map(|v| v.to_string());
        if run["status"] != "completed" {
            return Ok((Some("pending".into()), head, run_id));
        }
        let ci = match run["conclusion"].as_str() {
            Some("success") => "success",
            Some("failure") => "failure",
            Some("cancelled") => "cancelled",
            _ => "pending",
        };
        Ok((Some(ci.into()), head, run_id))
    }

    pub fn rerun(&self, run_id: &str) -> Result<()> {
        if run_id.is_empty() || !run_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Invalid rerun ID".into());
        }
        let mut command = Command::new(self.executable);
        command.args([
            "run",
            "rerun",
            run_id,
            "--failed",
            "--repo",
            self.repository,
        ]);
        super::bounded_nested(command, &[], std::time::Duration::from_secs(15))?;
        Ok(())
    }

    pub(super) fn cancel(&self, run: u64) -> Result<()> {
        let path = format!("repos/{}/actions/runs/{run}/cancel", self.repo()?);
        let mut command = Command::new(self.executable);
        command.args(["api", "--hostname", "github.com", "--method", "POST", &path]);
        super::bounded_nested(command, &[], std::time::Duration::from_secs(15))?;
        Ok(())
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

pub(super) fn already_failing(failed: &[String], main: &[String]) -> bool {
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
