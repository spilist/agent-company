use super::*;
use std::fs;

fn executable(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("gh-response");
    std::os::unix::fs::symlink(crate::process_support::fixture_binary(), &path).unwrap();
    path
}

#[test]
fn rerun_targets_failed_jobs_on_the_same_run() {
    let dir = tempfile::tempdir().unwrap();
    let binary = executable(dir.path());
    let args = dir.path().join("args");
    fs::write(dir.path().join("out"), "").unwrap();
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    gh.rerun("123").unwrap();
    let recorded = fs::read_to_string(&args).unwrap();
    assert!(recorded.contains("rerun") && recorded.contains("--failed"));
    assert!(
        recorded.contains("--repo") && recorded.contains("o/r"),
        "{recorded}"
    );
    assert!(gh.rerun("nope").is_err());
}

#[test]
fn merge_rejections_are_distinct_from_uncertain_outcomes() {
    let dir = tempfile::tempdir().unwrap();
    let binary = executable(dir.path());
    let gh = GitHub {
        repository: "o/r",
        executable: &binary,
    };
    let error = dir.path().join("err");
    for status in [405, 409, 422] {
        fs::write(&error, format!("rejected (HTTP {status})")).unwrap();
        assert!(gh.merge_head(1, &"1".repeat(40)).unwrap().is_none());
    }
    fs::write(&error, "network timeout").unwrap();
    assert!(gh.merge_head(1, &"1".repeat(40)).is_err());
    fs::remove_file(error).unwrap();
    fs::write(
        dir.path().join("out"),
        json!({"merged":true,"sha":"2".repeat(40)}).to_string(),
    )
    .unwrap();
    assert_eq!(
        gh.merge_head(1, &"1".repeat(40)).unwrap(),
        Some("2".repeat(40))
    );
}

#[test]
fn the_review_comment_listing_is_read_whole_or_refused() {
    let largest = "\u{1}".repeat(MAX_COMMENT_CHARACTERS);
    for (count, body, read) in [(3, &*largest, true), (500, "", true), (501, "", false)] {
        let dir = tempfile::tempdir().unwrap();
        let binary = executable(dir.path());
        let gh = GitHub {
            repository: "o/r",
            executable: &binary,
        };
        let comments: Vec<_> = (0..count).map(|id| json!({"id":id,"body":body})).collect();
        for page in 1..=6 {
            let items = comments.chunks(100).nth(page - 1).unwrap_or_default();
            fs::write(
                dir.path().join(format!("out-{page}")),
                json!(items).to_string(),
            )
            .unwrap();
        }
        match gh.issue_comments(7) {
            Ok(listed) => assert!(read && listed == comments, "{count}"),
            Err(error) => assert!(!read && error.to_string().contains("incomplete"), "{error}"),
        }
        let sent = fs::read_to_string(dir.path().join("args")).unwrap();
        let kept = "--jq map({id, body, created_at, updated_at, html_url, performed_via_github_app: {id: .performed_via_github_app.id}, user: {login: .user.login}})";
        assert!(sent.ends_with(kept), "{sent}");
    }
}
