use super::{
    Result,
    github::GitHub,
    github_publish::{REPO, ours},
};
use crate::storage;
use serde_json::{Value, json};
use std::{collections::HashSet, process::Command, time::Duration};

const PAGE: usize = 50;
const PAGES: usize = 10;
const FIELDS: &str = "map({number, state, title, author_association, user: {login: .user.login}, head: {ref: .head.ref, repo: {full_name: .head.repo.full_name}}, base: {repo: {id: .base.repo.id, full_name: .base.repo.full_name}}})";

struct Page {
    rows: Vec<Value>,
    links: Vec<String>,
}

fn response(bytes: &[u8]) -> Result<Page> {
    let text = std::str::from_utf8(bytes)?;
    let (head, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .ok_or("GitHub omitted HTTP headers")?;
    let mut lines = head.lines();
    let status = lines.next().ok_or("GitHub omitted HTTP status")?;
    let mut words = status.split_whitespace();
    if !words
        .next()
        .is_some_and(|word| matches!(word, "HTTP/1.1" | "HTTP/2" | "HTTP/2.0" | "HTTP/3"))
        || words.next() != Some("200")
    {
        return Err("GitHub returned an unexpected HTTP status".into());
    }
    let mut links = Vec::new();
    for line in lines {
        let (name, value) = line
            .split_once(':')
            .ok_or("Invalid GitHub response header")?;
        if name.eq_ignore_ascii_case("link") {
            links.extend(value.split(',').map(|part| part.trim().to_owned()));
        }
    }
    let rows = serde_json::from_str::<Value>(body)?
        .as_array()
        .cloned()
        .ok_or("Invalid GitHub pull request list")?;
    Ok(Page { rows, links })
}

fn next(links: &[String], repo_id: Option<u64>, page: usize) -> Result<bool> {
    let mut relations = HashSet::new();
    let mut has_next = false;
    let mut last_page = None;
    for link in links {
        let (url, relation) = link.split_once('>').ok_or("Invalid GitHub page link")?;
        let url = url.strip_prefix('<').ok_or("Invalid GitHub page link")?;
        let relation = relation
            .trim()
            .strip_prefix("; rel=\"")
            .and_then(|value| value.strip_suffix('"'))
            .ok_or("Invalid GitHub page relation")?;
        if !matches!(relation, "next" | "prev" | "first" | "last") || !relations.insert(relation) {
            return Err("Invalid or duplicate GitHub page relation".into());
        }
        let (path, query) = url
            .split_once('?')
            .ok_or("GitHub page link omitted query")?;
        let numeric = repo_id.map(|id| format!("https://api.github.com/repositories/{id}/pulls"));
        if path != format!("https://api.github.com/repos/{REPO}/pulls")
            && numeric.as_deref() != Some(path)
        {
            return Err("GitHub page link named a different host or repository".into());
        }
        let mut parameters = std::collections::HashMap::new();
        for parameter in query.split('&') {
            let (name, value) = parameter
                .split_once('=')
                .ok_or("Invalid GitHub page query")?;
            if parameters.insert(name, value).is_some() {
                return Err("Duplicate GitHub page parameter".into());
            }
        }
        if parameters.len() != 5
            || parameters.get("state") != Some(&"open")
            || parameters.get("sort") != Some(&"created")
            || parameters.get("direction") != Some(&"desc")
            || parameters.get("per_page") != Some(&"50")
        {
            return Err("Unexpected GitHub page query".into());
        }
        let number_text = parameters.get("page").ok_or("Invalid GitHub page number")?;
        let number = number_text
            .parse::<usize>()
            .ok()
            .filter(|value| *value > 0)
            .filter(|number| number.to_string() == **number_text)
            .ok_or("Invalid GitHub page number")?;
        if (relation == "next" && number != page + 1)
            || (relation == "prev" && number.checked_add(1) != Some(page))
            || (relation == "first" && number != 1)
            || (relation == "last" && number < page)
        {
            return Err("Unexpected GitHub page order".into());
        }
        has_next |= relation == "next";
        if relation == "last" {
            last_page = Some(number);
        }
    }
    if has_next && last_page.is_some_and(|last| last <= page) {
        return Err("Contradictory GitHub page links".into());
    }
    Ok(has_next)
}

fn pages(mut get: impl FnMut(usize) -> Result<Page>) -> Result<Vec<Value>> {
    let mut all = Vec::new();
    let mut seen = HashSet::new();
    let mut repo_id = None;
    for page in 1..=PAGES {
        let Page { rows, links } = get(page)?;
        if rows.len() > PAGE {
            return Err("GitHub returned an oversized page".into());
        }
        for row in &rows {
            let number = row["number"]
                .as_u64()
                .filter(|number| *number > 0)
                .ok_or("Invalid PR number")?;
            if !seen.insert(number) {
                return Err("Duplicate PR number in listing".into());
            }
            let id = row["base"]["repo"]["id"]
                .as_u64()
                .filter(|id| *id > 0)
                .ok_or("Invalid GitHub repository ID")?;
            if row["state"] != "open"
                || row["base"]["repo"]["full_name"] != REPO
                || repo_id.is_some_and(|prior| prior != id)
            {
                return Err("Unexpected GitHub pull request state or repository".into());
            }
            repo_id = Some(id);
        }
        let more = next(&links, repo_id, page)?;
        all.extend(rows);
        if !more {
            return Ok(all);
        }
    }
    Err("GitHub pull request listing was incomplete".into())
}

fn stable(mut get: impl FnMut(usize) -> Result<Page>) -> Result<Vec<Value>> {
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
        let mut command = Command::new(gh.executable);
        command.args([
            "api",
            "--include",
            "--hostname",
            "github.com",
            "--method",
            "GET",
            &path,
            "--jq",
            FIELDS,
        ]);
        response(&super::bounded_nested_limit(
            command,
            &[],
            Duration::from_secs(15),
            256 * 1024,
        )?)
    })
}

fn external(rows: Vec<Value>) -> Result<Vec<Value>> {
    let mut found = Vec::new();
    for row in rows {
        if row["state"] != "open" || row["base"]["repo"]["full_name"] != REPO {
            return Err("Unexpected GitHub pull request state or repository".into());
        }
        let association = row["author_association"]
            .as_str()
            .ok_or("Missing author association")?;
        match association {
            "OWNER" | "MEMBER" => continue,
            "COLLABORATOR" | "CONTRIBUTOR" | "FIRST_TIMER" | "FIRST_TIME_CONTRIBUTOR" | "NONE" => {}
            _ => return Err("Unknown GitHub author association".into()),
        }
        let queue_like = row["head"]["repo"]["full_name"] == REPO
            && row["head"]["ref"]
                .as_str()
                .and_then(|name| name.strip_prefix("ac-report-"))
                .is_some_and(|suffix| {
                    suffix.len() == 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
                });
        if queue_like {
            return Err("Cannot verify whether a queue-like pull request is internal".into());
        }
        let number = row["number"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("Invalid PR number")?;
        let author = match &row["user"]["login"] {
            Value::Null => "unknown",
            Value::String(login) => {
                let base = login.strip_suffix("[bot]").unwrap_or(login);
                if base.is_empty()
                    || base.len() > 39
                    || !base.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err("Invalid PR author".into());
                }
                login
            }
            _ => return Err("Invalid PR author".into()),
        };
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
        json!({"number":number,"state":"open","base":{"repo":{"id":42,"full_name":REPO}},"user":{"login":"fixture-user"},"title":"Synthetic contribution","author_association":association})
    }
    fn link(page: usize, relation: &str) -> String {
        format!(
            "<https://api.github.com/repositories/42/pulls?state=open&sort=created&direction=desc&per_page=50&page={page}>; rel=\"{relation}\""
        )
    }
    fn fixture_page(rows: Vec<Value>, next_page: Option<usize>) -> Page {
        Page {
            rows,
            links: next_page
                .map(|next| vec![link(next, "next")])
                .unwrap_or_default(),
        }
    }
    #[test]
    fn pages_are_complete_and_changed_or_partial_scans_fail() {
        let all = pages(|page| match page {
            1 => Ok(fixture_page(
                (1..=49).map(|n| row(n, "CONTRIBUTOR")).collect(),
                Some(2),
            )),
            2 => Ok(fixture_page(vec![row(50, "NONE")], None)),
            _ => unreachable!(),
        })
        .unwrap();
        assert_eq!(all.len(), 50);
        assert!(
            pages(|page| if page == 1 {
                Ok(fixture_page(all[..49].to_vec(), Some(2)))
            } else {
                Err("fixture outage".into())
            })
            .is_err()
        );
        assert!(
            pages(|number| Ok(fixture_page(
                vec![row(number as u64, "NONE")],
                Some(number + 1)
            )))
            .is_err()
        );
        assert!(
            pages(|number| Ok(fixture_page(
                vec![row(1, if number == 1 { "OWNER" } else { "NONE" })],
                (number == 1).then_some(2)
            )))
            .is_err()
        );
        let mut read = 0;
        assert!(
            stable(|_| {
                read += 1;
                Ok(fixture_page(vec![row(read, "CONTRIBUTOR")], None))
            })
            .is_err()
        );
    }
    #[test]
    fn fork_and_queue_are_distinct_and_hidden_changes_change_summary() {
        let mut bot = row(6, "NONE");
        bot["head"] =
            json!({"ref":"ac-report-0123456789abcdef0123456789abcdef","repo":{"full_name":REPO}});
        assert!(external(vec![bot.clone()]).is_err());
        bot["author_association"] = json!("OWNER");
        assert!(external(vec![bot.clone()]).unwrap().is_empty());
        bot["author_association"] = json!("NONE");
        bot["head"]["repo"]["full_name"] = json!("fixture-fork/agent-company");
        assert_eq!(external(vec![bot]).unwrap().len(), 1);
        let mut collaborator = row(7, "COLLABORATOR");
        collaborator["head"] = json!({"ref":"community-fix","repo":{"full_name":REPO}});
        assert_eq!(external(vec![collaborator]).unwrap().len(), 1);
        let first = external((1..=8).map(|n| row(n, "CONTRIBUTOR")).collect()).unwrap();
        let mut second = first.clone();
        second[7]["title"] = json!("A later change");
        assert_ne!(summary(&first).unwrap(), summary(&second).unwrap());
        let mut recent = first.clone();
        recent.insert(0, external(vec![row(51, "CONTRIBUTOR")]).unwrap().remove(0));
        assert!(summary(&recent).unwrap().contains("#51"));
        assert!(summary(&first).unwrap().chars().count() <= 300);
        assert!(external(vec![row(8, "UNKNOWN")]).is_err());
        let mut robot = row(99, "NONE");
        robot["user"]["login"] = json!("dependabot[bot]");
        assert_eq!(
            external(vec![robot]).unwrap()[0]["author"],
            "dependabot[bot]"
        );
        let mut deleted = row(100, "CONTRIBUTOR");
        deleted["user"]["login"] = Value::Null;
        assert_eq!(external(vec![deleted]).unwrap()[0]["author"], "unknown");
    }
    #[test]
    fn links_are_validated_without_following_untrusted_urls() {
        assert!(next(&[link(2, "next")], Some(42), 1).unwrap());
        assert!(!next(&[link(1, "prev")], Some(42), 2).unwrap());
        assert!(next(&[link(3, "next")], Some(42), 1).is_err());
        assert!(next(&[link(2, "next"), link(2, "next")], Some(42), 1).is_err());
        assert!(
            next(
                &[link(2, "next").replace("api.github.com", "attacker.example")],
                Some(42),
                1
            )
            .is_err()
        );
        assert!(next(&[link(2, "next").replace("/42/", "/43/")], Some(42), 1).is_err());
        assert!(
            next(
                &[link(2, "next").replace("state=open", "state=closed")],
                Some(42),
                1
            )
            .is_err()
        );
        assert!(next(&[link(2, "next")], None, 1).is_err());
        assert!(next(&[link(2, "next"), link(1, "last")], Some(42), 1).is_err());
        assert!(next(&[link(2, "next").replace("page=2", "page=02")], Some(42), 1).is_err());
        let header = format!("HTTP/2.0 200 OK\r\nLink: {}\r\n\r\n[]", link(2, "next"));
        assert_eq!(response(header.as_bytes()).unwrap().links.len(), 1);
        assert!(response(b"HTTP/2.0 500 error\n\n[]").is_err());
        assert!(response(b"[]").is_err());
    }
}
