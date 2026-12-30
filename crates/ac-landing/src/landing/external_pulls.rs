//! Read-only discovery of external pull requests. Delivery is deliberately separate.
use super::{
    Result,
    github::GitHub,
    github_publish::{REPO, ours},
};
use serde_json::{Value, json};

const PAGE: usize = 50;
const PAGES: usize = 10;
const FIELDS: &str = "map({number, state, title, author_association, user: {login: .user.login}, base: {repo: {full_name: .base.repo.full_name}}})";

// Never return a prefix of the list as a successful observation.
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

fn discover(gh: &GitHub) -> Result<Vec<Value>> {
    pages(|page| {
        let path = format!("repos/{REPO}/pulls?state=open&per_page={PAGE}&page={page}");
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
    for row in rows {
        if row["state"] != "open" || row["base"]["repo"]["full_name"] != REPO {
            return Err("Unexpected GitHub pull request state or repository".into());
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

/// Candidate data only. Calling this does not notify anyone or mutate the journal.
pub fn list() -> Result<Value> {
    Ok(json!({"repository": REPO, "pulls": external(discover(&ours())?)}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(number: u64, association: &str) -> Value {
        json!({"number":number,"state":"open","base":{"repo":{"full_name":REPO}},"user":{"login":"fixture-user"},"title":"Synthetic contribution","author_association":association})
    }
    #[test]
    fn pages_and_partial_failure() {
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
    }
    #[test]
    fn external_numbers_are_stable_and_internal_authors_are_excluded() {
        let all = external(vec![row(1446, "FIRST_TIME_CONTRIBUTOR"), row(2, "OWNER")]).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0]["key"], "external-pull-spilist-agent-company-1446");
        assert_eq!(
            all[0]["url"],
            "https://github.com/spilist/agent-company/pull/1446"
        );
        assert!(external(vec![row(5, "UNKNOWN")]).is_err());
    }
}
