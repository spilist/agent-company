use super::*;

#[test]
fn a_clean_advance_rebuilds_the_same_report_and_a_real_conflict_stops_it() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    let git = |args: &[&str]| line(repo, args).unwrap();
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "Worker"]);
    git(&["config", "user.email", concat!("worker@", "example.test")]);
    let change = |file: &str, value: &str| {
        fs::write(repo.join(file), value).unwrap();
        git(&["add", file]);
        git(&["commit", "-qm", value]);
        git(&["rev-parse", "HEAD"])
    };
    let base = change("shared", "base");
    git(&["switch", "-qc", "report"]);
    let report = change("shared", "worker");
    git(&["switch", "-q", "main"]);
    let original = integrate(repo, &base, &report).unwrap().unwrap();
    let next = change("other", "upstream");
    let rebuilt = integrate(repo, &next, &report).unwrap().unwrap();
    assert_ne!(original, rebuilt);
    assert_eq!(rebuilt, integrate(repo, &next, &report).unwrap().unwrap());
    assert_eq!(git(&["show", &format!("{}:shared", rebuilt.0)]), "worker");
    assert_eq!(git(&["show", &format!("{}:other", rebuilt.0)]), "upstream");
    let conflict = change("shared", "different");
    assert!(integrate(repo, &conflict, &report).unwrap().is_none());
    assert!(integrate(repo, &conflict, &"0".repeat(40)).is_err());
}
