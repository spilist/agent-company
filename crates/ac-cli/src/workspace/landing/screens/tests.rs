use super::{Pair, fixture, read};
use serde_json::json;
use std::fs;

#[cfg(test)]
#[test]
fn reading_screen_evidence_rejects_a_failed_candidate_rule() {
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
    let out = dir.path().join("ac-screens").join(pair.merge);
    let failed = json!({"origin":"fixture","screens":[{"screen":"level0","size":"390x844-touch","rules":[{"rule":"no-horizontal-overflow","pass":false,"actual":"scrollWidth - innerWidth = 3"}]}]});
    fs::write(
        out.join("after/rules.json"),
        serde_json::to_vec(&failed).unwrap(),
    )
    .unwrap();
    let mut saved = evidence;
    saved["rules"]["after"] = failed;
    fs::write(
        out.join("screens.json"),
        serde_json::to_vec_pretty(&saved).unwrap(),
    )
    .unwrap();
    let error = read(dir.path(), &pair, false).unwrap_err().to_string();
    assert!(error.contains("no-horizontal-overflow"), "{error}");
}
