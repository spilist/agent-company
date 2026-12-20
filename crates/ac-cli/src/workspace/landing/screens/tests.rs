use super::{Pair, fixture, read, record};
use serde_json::json;
use std::fs;

#[test]
fn a_broken_base_allows_a_repair_but_a_broken_candidate_cannot_be_recorded_or_reused() {
    let dir = tempfile::tempdir().unwrap();
    let (base, head, merge, tree) = (
        "a".repeat(40),
        "b".repeat(40),
        "c".repeat(40),
        "d".repeat(40),
    );
    let pair = Pair {
        base: &base,
        head: &head,
        merge: &merge,
        tree: &tree,
    };
    let evidence = fixture(dir.path(), &pair, false).unwrap();
    assert!(evidence["rules"]["after"].is_object());
    let out = dir.path().join("ac-screens").join(pair.merge);
    let failed = json!({"origin":"fixture","screens":[{"screen":"level0","size":"390x844-touch","rules":[{"rule":"no-horizontal-overflow","pass":false,"actual":"scrollWidth - innerWidth = 3"}]}]});
    fs::write(
        out.join("before/rules.json"),
        serde_json::to_vec(&failed).unwrap(),
    )
    .unwrap();
    fs::remove_file(out.join("screens.json")).unwrap();
    let mut recorded = record(&out, &pair).unwrap();
    assert_eq!(recorded["rules"]["before"], failed);

    fs::write(
        out.join("after/rules.json"),
        serde_json::to_vec(&failed).unwrap(),
    )
    .unwrap();
    fs::remove_file(out.join("screens.json")).unwrap();
    let error = record(&out, &pair).unwrap_err().to_string();
    assert!(error.contains("no-horizontal-overflow"), "{error}");
    assert!(!out.join("screens.json").exists());

    recorded["rules"]["after"] = failed;
    fs::write(
        out.join("screens.json"),
        serde_json::to_vec_pretty(&recorded).unwrap(),
    )
    .unwrap();
    let error = read(dir.path(), &pair, false).unwrap_err().to_string();
    assert!(error.contains("no-horizontal-overflow"), "{error}");
}
