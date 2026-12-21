use super::{Result, hash};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub fn endpoint(repo: &str, number: Option<&str>) -> Result<String> {
    let parts: Vec<_> = repo.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|part| {
            part.is_empty()
                || !part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
    {
        return Err("repository must be an explicit OWNER/REPO".into());
    }
    let mut path = format!("repos/{}/issues", repo.to_ascii_lowercase());
    if let Some(number) = number {
        if number.parse::<u64>().ok().filter(|n| *n > 0).is_none()
            || !number.bytes().all(|c| c.is_ascii_digit())
        {
            return Err("issue number must be a positive integer".into());
        }
        path.push('/');
        path.push_str(&number.parse::<u64>()?.to_string());
    }
    Ok(path)
}

pub fn invoke(method: &str, path: &str, input: Option<&Value>) -> Result<Value> {
    let mut command = Command::new("gh");
    command.args(["api", "--hostname", "github.com", "--method", method, path]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if input.is_some() {
        command.args(["--input", "-"]).stdin(Stdio::piped());
    }
    let mut child = command.spawn()?;
    if let Some(input) = input {
        let encoded = serde_json::to_vec(input)?;
        let write = child
            .stdin
            .take()
            .ok_or("GitHub input pipe unavailable")?
            .write_all(&encoded);
        if let Err(error) = write {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.into());
        }
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(format!(
            "GitHub {method} failed ({}); {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

pub(crate) fn ordinary_issue(issue: &Value) -> Result<()> {
    if issue.get("pull_request").is_some() {
        return Err("target must be an issue, not a pull request".into());
    }
    Ok(())
}

pub fn read(repo: &str, number: &str) -> Result<Value> {
    let result = invoke("GET", &endpoint(repo, Some(number))?, None)?;
    ordinary_issue(&result)?;
    normalize(&result)?;
    Ok(result)
}

pub fn normalize(issue: &Value) -> Result<Value> {
    let title = issue["title"].as_str().ok_or("GitHub issue has no title")?;
    let body = match &issue["body"] {
        Value::String(s) => s.as_str(),
        Value::Null => "",
        _ => return Err("GitHub issue body is invalid".into()),
    };
    let mut labels = issue["labels"]
        .as_array()
        .ok_or("GitHub issue has no labels")?
        .iter()
        .map(|label| {
            label["name"]
                .as_str()
                .map(str::to_lowercase)
                .ok_or("GitHub label has no name")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    labels.sort_by_key(|s| s.to_lowercase());
    Ok(json!({"title":title,"body":body,"labels":labels}))
}

pub fn fingerprint(issue: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&normalize(issue)?)?))
}
