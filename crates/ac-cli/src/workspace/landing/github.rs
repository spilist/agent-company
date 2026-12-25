//! GitHub transport for exact-head merges, CI observations and reruns.
use super::Result;
use serde_json::{Value, json};
use std::{path::Path, process::Command};

const COMMENT_FIELDS: &str = "map({id, body, created_at, updated_at, html_url, performed_via_github_app: {id: .performed_via_github_app.id}, user: {login: .user.login}})";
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

    /// Issue comments in chronological order; pagination follows `per_page=100`.
    /// A caller that needs the external review treats Err as unknown (never pass)
    /// and never caches unknown.
    pub fn issue_comments(&self, number: u64) -> Result<Vec<Value>> {
        const MAX_PAGES: u32 = 5;
        if number == 0 {
            return Err("Issue number must be positive".into());
        }
        let mut all = Vec::new();
        for page in 1..=MAX_PAGES + 1 {
            let path = format!(
                "repos/{}/issues/{number}/comments?per_page=100&page={page}",
                self.repo()?
            );
            let Value::Array(items) = self.projected(&path, COMMENT_FIELDS, COMMENT_PAGE_BYTES)?
            else {
                return Err("GitHub issue comments are invalid".into());
            };
            if page > MAX_PAGES {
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
        Err("GitHub issue comments listing is incomplete".into())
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
