use super::{
    Result,
    github::GitHub,
    github_publish::{REPO, ours},
};
use crate::storage;
use serde_json::{Value, json};

const PAGE: usize = 50;
const PAGES: usize = 10;
const FIELDS: &str = "map({number, state, title, author_association, user: {login: .user.login}, head: {ref: .head.ref, repo: {full_name: .head.repo.full_name}}, base: {repo: {full_name: .base.repo.full_name}}})";

fn pages(mut get: impl FnMut(usize) -> Result<Vec<Value>>) -> Result<Vec<Value>> {
    let mut all = Vec::new();
    for page in 1..=PAGES {
        let rows = get(page)?;
        if rows.len() > PAGE {
            return Err("GitHub returned an oversized page".into());
        }
        let full = rows.len() == PAGE;
        all.extend(rows);
        if !full {
            return Ok(all);
        }
    }
    Err("GitHub pull request listing was incomplete".into())
}

fn stable(mut get: impl FnMut(usize) -> Result<Vec<Value>>) -> Result<Vec<Value>> {
    let first = pages(&mut get)?;
    let second = pages(&mut get)?;
    if first != second {
        return Err("GitHub pull request listing changed during observation".into());
    }
    Ok(first)
}

fn discover(gh: &GitHub) -> Result<Vec<Value>> {
    stable(|page| {
        let path = format!(
            "repos/{REPO}/pulls?state=open&sort=created&direction=desc&per_page={PAGE}&page={page}"
        );
        gh.list(&[
            "api",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            &path,
            "--jq",
            FIELDS,
        ])
    })
}

fn external(rows: Vec<Value>) -> Result<Vec<Value>> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        if row["state"] != "open" || row["base"]["repo"]["full_name"] != REPO {
            return Err("Unexpected GitHub pull request state or repository".into());
        }
        let queued = row["head"]["repo"]["full_name"] == REPO
            && row["head"]["ref"]
                .as_str()
                .and_then(|name| name.strip_prefix("ac-report-"))
                .is_some_and(|suffix| {
                    suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
                });
        if queued {
            continue;
        }
        let association = row["author_association"]
            .as_str()
            .ok_or("Missing author association")?;
        match association {
            "OWNER" | "MEMBER" => continue,
            "COLLABORATOR" | "CONTRIBUTOR" | "FIRST_TIMER" | "FIRST_TIME_CONTRIBUTOR" | "NONE" => {
                ()
            }
            _ => return Err("Unknown GitHub author association".into()),
        }
        let number = row["number"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("Invalid PR number")?;
        if !seen.insert(number) {
            return Err("Duplicate PR number in listing".into());
        }
        let author = row["user"]["login"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 39
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .ok_or("Invalid PR author")?;
        let title = row["title"]
            .as_str()
            .filter(|s| !s.is_empty() && s.chars().count() <= 256)
            .ok_or("Invalid PR title")?;
        let key = format!("external-pull-spilist-agent-company-{number}");
        found.push(json!({"key":key,"number":number,"author":author,"title":title,"url":format!("https://github.com/{REPO}/pull/{number}")}));
    }
    Ok(found)
}

fn summary(pulls: &[Value]) -> Result<String> {
    let digest = storage::digest(&serde_json::to_vec(pulls)?);
    let mut names = Vec::new();
    for pull in pulls {
        let title: String = pull["title"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(80)
            .collect();
        names.push(format!(
            "#{} · {} · {}",
            pull["number"],
            pull["author"].as_str().unwrap_or_default(),
            title
        ));
    }
    let preview: String = names.join("; ").chars().take(220).collect();
    Ok(format!(
        "{} external contributions · {} · {}",
        pulls.len(),
        preview,
        &digest[..12]
    ))
}

pub fn check() -> Result<bool> {
    let pulls = external(discover(&ours())?)?;
    if pulls.is_empty() {
        return Ok(true);
    }
    println!("{}", summary(&pulls)?);
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(number: u64, association: &str) -> Value {
        json!({"number":number,"state":"open","base":{"repo":{"full_name":REPO}},"user":{"login":"fixture-user"},"title":"Synthetic contribution","author_association":association})
    }
    #[test]
    fn pages_are_complete_and_changed_or_partial_scans_fail() {
        let all = pages(|page| match page {
            1 => Ok((1..=50).map(|n| row(n, "CONTRIBUTOR")).collect()),
            2 => Ok(vec![row(51, "NONE")]),
            _ => unreachable!(),
        })
        .unwrap();
        assert_eq!(all.len(), 51);
        assert!(
            pages(|page| if page == 1 {
                Ok(all[..50].to_vec())
            } else {
                Err("fixture outage".into())
            })
            .is_err()
        );
        assert!(pages(|_| Ok(all[..50].to_vec())).is_err());
        let mut read = 0;
        assert!(
            stable(|_| {
                read += 1;
                Ok(vec![row(read, "CONTRIBUTOR")])
            })
            .is_err()
        );
    }
    #[test]
    fn fork_and_queue_are_distinct_and_hidden_changes_change_summary() {
        let mut bot = row(6, "NONE");
        bot["head"] =
            json!({"ref":"ac-report-0123456789abcdef0123456789abcdef","repo":{"full_name":REPO}});
        assert!(external(vec![bot.clone()]).unwrap().is_empty());
        bot["head"]["repo"]["full_name"] = json!("fixture-fork/agent-company");
        assert_eq!(external(vec![bot]).unwrap().len(), 1);
        let first = external((1..=8).map(|n| row(n, "CONTRIBUTOR")).collect()).unwrap();
        let mut second = first.clone();
        second[7]["title"] = json!("A later change");
        assert_ne!(summary(&first).unwrap(), summary(&second).unwrap());
        let mut recent = first.clone();
        recent.insert(0, external(vec![row(51, "CONTRIBUTOR")]).unwrap().remove(0));
        assert!(summary(&recent).unwrap().contains("#51"));
        assert!(summary(&first).unwrap().chars().count() <= 300);
        assert!(external(vec![row(8, "UNKNOWN")]).is_err());
    }
}
