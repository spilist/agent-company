use super::*;
use crate::fixture::git;

fn bound_promise<'a>(view: &'a Value, id: &str) -> &'a Value {
    let rows = view["promises"].as_array().unwrap();
    rows.iter().find(|p| p["id"] == id).unwrap()
}

fn commit_checkout(w: &Workspace) -> (std::path::PathBuf, String) {
    let repo = w.directory.path().join("checkout");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-b", "main"]);
    std::fs::write(repo.join("base.txt"), "base\n").unwrap();
    git(&repo, &["add", "base.txt"]);
    git(&repo, &["commit", "-m", "base"]);
    let base = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "-b", "feature"]);
    std::fs::write(repo.join("feature.txt"), "feature\n").unwrap();
    git(&repo, &["add", "feature.txt"]);
    git(&repo, &["commit", "-m", "feature"]);
    let feature = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", &base]);
    (repo, feature)
}

#[test]
fn a_commit_not_on_main_stays_open_then_closes_on_main() {
    let w = Workspace::new();
    let main = start(&w);
    let (repo, feature) = commit_checkout(&w);
    // The promise's conversation is about main, so its repository is ac,
    // whose checkout this test maps to the fixture repository.
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": repo}).to_string(),
    )
    .unwrap();
    w.apply("promise-commit", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the commit on main.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    let view = w.show();
    let bound = bound_promise(&view, "promise-commit");
    assert_eq!(bound["status"], "open");
    assert_eq!(bound["checkable"], true);
    assert_eq!(bound["outcome_holds"], false);
    // A later write must not silently close it: the commit is known to the
    // checkout but is not an ancestor of origin/main yet.
    w.apply(
        "later-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"A later note."}),
    );
    let view = w.show();
    let bound = bound_promise(&view, "promise-commit");
    assert_eq!(bound["status"], "open");
    assert_eq!(bound["outcome_holds"], false);
    // Once the commit enters main, the next write closes only its promise.
    git(&repo, &["update-ref", "refs/remotes/origin/main", &feature]);
    w.apply(
        "merged-note",
        "commander",
        json!({"operation":"comment","thread":main,"body":"Merged."}),
    );
    let view = w.show();
    let bound = bound_promise(&view, "promise-commit");
    assert_eq!(bound["status"], "fulfilled");
    assert_eq!(bound["evidence"], feature);
    assert_eq!(bound["resolution"], "auto-close-promise-commit");
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": w.directory.path().join("absent")}).to_string(),
    )
    .unwrap();
    w.apply("promise-missing", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see a commit with no checkout.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    let view = w.show();
    let missing = bound_promise(&view, "promise-missing");
    assert_eq!(missing["status"], "open");
    assert_eq!(missing["checkable"], false);
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": repo}).to_string(),
    )
    .unwrap();
    w.apply("promise-unknown", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see an unknown commit.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":"0123456789abcdef0123456789abcdef01234567"}));
    let view = w.show();
    let unknown = bound_promise(&view, "promise-unknown");
    assert_eq!(unknown["status"], "open");
    assert_eq!(unknown["checkable"], false);
}
