use super::*;

#[test]
fn an_advanced_main_rebuilds_the_report_while_a_conflict_or_a_replaced_main_holds_it() {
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

    let bound = |binding: Value, main: &str| super::super::stale::bound(repo, &binding, main);
    assert_eq!(bound(Value::Null, &next).unwrap(), (next.clone(), false));
    let kept = bound(json!({"base":next}), &next).unwrap();
    assert_eq!(kept, (next.clone(), false));
    let moved = bound(json!({"base":base}), &next).unwrap();
    assert_eq!(moved, (base.clone(), true));
    for (bound_to, main) in [(&next, &base), (&next, &report), (&"0".repeat(40), &next)] {
        let held = bound(json!({"base":bound_to}), main).unwrap_err();
        assert!(held.to_string().contains("Reconcile the publication"));
    }
    let stale = super::super::stale::superseded;
    assert!(stale(repo, &base, &next).unwrap());
    assert!(!stale(repo, &next, &next).unwrap());
    assert!(stale(repo, &next, &base).is_err());
}
