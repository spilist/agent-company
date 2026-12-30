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
    let missing_first_next = || {
        stable(|_| {
            Ok(Page {
                rows: vec![row(1, "NONE")],
                links: vec![link(3, "last")],
            })
        })
    };
    assert!(missing_first_next().is_err());
    assert!(missing_first_next().is_err());
    let missing_later_next = || {
        stable(|number| {
            Ok(Page {
                rows: vec![row(number as u64, "NONE")],
                links: if number == 1 {
                    vec![link(2, "next"), link(3, "last")]
                } else {
                    vec![]
                },
            })
        })
    };
    assert!(missing_later_next().is_err());
    assert!(missing_later_next().is_err());
    let previous_only = || {
        stable(|number| {
            Ok(Page {
                rows: vec![row(number as u64, "NONE")],
                links: if number == 1 {
                    vec![link(2, "next"), link(3, "last")]
                } else {
                    vec![link(1, "prev")]
                },
            })
        })
    };
    assert!(previous_only().is_err());
    assert!(previous_only().is_err());
    let empty_last = || {
        stable(|number| {
            Ok(Page {
                rows: if number == 1 {
                    vec![row(1, "NONE")]
                } else {
                    vec![]
                },
                links: if number == 1 {
                    vec![link(2, "next"), link(2, "last")]
                } else {
                    vec![link(1, "prev")]
                },
            })
        })
    };
    assert!(empty_last().is_err());
    assert!(empty_last().is_err());
    assert!(
        pages(|_| Ok(fixture_page(vec![], None)))
            .unwrap()
            .is_empty()
    );
    assert!(
        pages(|number| {
            Ok(Page {
                rows: vec![row(number as u64, "NONE")],
                links: match number {
                    1 => vec![link(2, "next"), link(3, "last")],
                    2 => vec![link(3, "next")],
                    3 => vec![],
                    _ => unreachable!(),
                },
            })
        })
        .is_ok()
    );
    assert!(
        pages(|number| {
            Ok(Page {
                rows: vec![row(number as u64, "NONE")],
                links: if number == 1 {
                    vec![link(2, "next"), link(3, "last")]
                } else {
                    vec![link(3, "next"), link(4, "last")]
                },
            })
        })
        .is_err()
    );
}
#[test]
fn fork_and_queue_are_distinct_and_hidden_changes_change_summary() {
    let mut bot = row(6, "NONE");
    bot["head"] =
        json!({"ref":"ac-report-0123456789abcdef0123456789abcdef","repo":{"full_name":REPO}});
    assert_eq!(external(vec![bot.clone()]).unwrap().uncertain.len(), 1);
    bot["author_association"] = json!("OWNER");
    assert!(external(vec![bot.clone()]).unwrap().found.is_empty());
    bot["author_association"] = json!("NONE");
    bot["head"]["repo"]["full_name"] = json!("fixture-fork/agent-company");
    assert_eq!(external(vec![bot]).unwrap().found.len(), 1);
    let mut collaborator = row(7, "COLLABORATOR");
    collaborator["head"] = json!({"ref":"community-fix","repo":{"full_name":REPO}});
    assert_eq!(external(vec![collaborator]).unwrap().found.len(), 1);
    let first = external((1..=8).map(|n| row(n, "CONTRIBUTOR")).collect()).unwrap();
    let mut second = external((1..=8).map(|n| row(n, "CONTRIBUTOR")).collect()).unwrap();
    second.found[7]["title"] = json!("A later change");
    assert_ne!(summary(&first).unwrap(), summary(&second).unwrap());
    let mut recent = external((1..=8).map(|n| row(n, "CONTRIBUTOR")).collect()).unwrap();
    recent.found.insert(
        0,
        external(vec![row(51, "CONTRIBUTOR")])
            .unwrap()
            .found
            .remove(0),
    );
    assert!(summary(&recent).unwrap().contains("#51"));
    assert!(summary(&first).unwrap().chars().count() <= 300);
    assert!(summary(&first).unwrap().contains('…'));
    assert!(external(vec![row(8, "UNKNOWN")]).is_err());
    let mut robot = row(99, "NONE");
    robot["user"]["login"] = json!("dependabot[bot]");
    assert_eq!(
        external(vec![robot]).unwrap().found[0]["author"],
        "dependabot[bot]"
    );
    let mut deleted = row(100, "CONTRIBUTOR");
    deleted["user"]["login"] = Value::Null;
    assert_eq!(
        external(vec![deleted]).unwrap().found[0]["author"],
        "unknown"
    );
    let mut ambiguous = row(101, "NONE");
    ambiguous["head"] =
        json!({"ref":"ac-report-0123456789abcdef0123456789abcdef","repo":{"full_name":REPO}});
    let mixed = external(vec![row(102, "CONTRIBUTOR"), ambiguous]).unwrap();
    let shown = summary(&mixed).unwrap();
    assert!(shown.contains("1 external contributions · 1 queue-like origin unknown"));
    assert!(shown.contains("#102 · fixture-user"));
    let mut long = row(103, "CONTRIBUTOR");
    long["title"] = json!("a".repeat(81));
    assert!(
        summary(&external(vec![long]).unwrap())
            .unwrap()
            .contains('…')
    );
}
#[test]
fn links_are_validated_without_following_untrusted_urls() {
    assert!(next(&[link(2, "next")], Some(42), 1).unwrap().0);
    assert!(!next(&[link(1, "prev")], Some(42), 2).unwrap().0);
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
