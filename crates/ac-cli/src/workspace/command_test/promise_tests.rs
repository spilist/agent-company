use super::*;
use crate::fixture::git;
use crate::next_result::{accept, report, take};

#[test]
fn a_matching_outcome_event_closes_only_its_promise() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("bind-b", "worker-b", binding(1, "worker-b"));
    w.apply("p-match", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the task accepted.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"task","outcome_reference":task,"outcome_phase":"accepted"}));
    w.apply("p-other", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will wait for a comment.","deadline":"1900-12-20T00:00:00Z","outcome_kind":"comment","outcome_reference":"absent"}));
    let view = w.show();
    let p = found(&view, "promises", "id", "p-match");
    assert_eq!(p["checkable"], true);
    assert_eq!(p["outcome_holds"], false);
    let pickup = take(&w, "take", "worker-b", &task);
    let sortie = pickup["result"]["key"].as_str().unwrap();
    report(&w, "report", "worker-b", &task, sortie);
    let view = w.show();
    let reported = found(&view, "promises", "id", "p-match");
    assert_eq!(reported["status"], "open");
    accept(&w, "accept", "worker-b", &task, "Closed on report alone.");
    let view = w.show();
    let accepted = found(&view["journal"], "tasks", "id", &task);
    assert_eq!(accepted["state"]["phase"], "accepted");
    let p = found(&view, "promises", "id", "p-match");
    assert_eq!(p["status"], "fulfilled");
    assert_eq!(p["evidence"], task);
    assert_eq!(p["resolution"], "auto-close-p-match");
    let other = found(&view, "promises", "id", "p-other");
    assert_eq!(other["status"], "open");
    assert_eq!(other["checkable"], false);
    w.reject("resolve-closed", "worker-a", json!({"operation":"resolve_promise","thread":main,"promise":"p-match","evidence":task,"reason":null}));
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
    let map_checkout = |path: &std::path::Path| {
        let file = w.directory.path().join("repositories.json");
        std::fs::write(file, json!({"ac": path}).to_string()).unwrap();
    };
    map_checkout(&repo);
    w.apply("promise-commit", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see the commit on main.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    let view = w.show();
    let bound = found(&view, "promises", "id", "promise-commit");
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
    let bound = found(&view, "promises", "id", "promise-commit");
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
    let bound = found(&view, "promises", "id", "promise-commit");
    assert_eq!(bound["status"], "fulfilled");
    assert_eq!(bound["evidence"], feature);
    assert_eq!(bound["resolution"], "auto-close-promise-commit");
    map_checkout(&w.directory.path().join("absent"));
    w.apply("promise-missing", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see a commit with no checkout.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":feature}));
    let view = w.show();
    let missing = found(&view, "promises", "id", "promise-missing");
    assert_eq!(missing["status"], "open");
    assert_eq!(missing["checkable"], false);
    map_checkout(&repo);
    w.apply("promise-unknown", "worker-a", json!({"operation":"promise","thread":main,"source":"intent","body":"I will see an unknown commit.","deadline":"2099-12-20T00:00:00Z","outcome_kind":"commit","outcome_reference":"0123456789abcdef0123456789abcdef01234567"}));
    let view = w.show();
    let unknown = found(&view, "promises", "id", "promise-unknown");
    assert_eq!(unknown["status"], "open");
    assert_eq!(unknown["checkable"], false);
}
