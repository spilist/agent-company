use super::*;

#[test]
fn reservation_revalidates_the_retained_photographs_before_installation() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let pair = screens::Pair {
        base: BASE,
        head: HEAD,
        merge: TRIAL,
        tree: TREE,
    };
    let reserved = screens::fixture(dir, &pair, true).unwrap();
    screens::validate_reserved(dir, &reserved).unwrap();
    fs::remove_file(
        dir.join("ac-screens")
            .join(TRIAL)
            .join("before/level0-390x844-touch.png"),
    )
    .unwrap();
    assert!(screens::validate_reserved(dir, &reserved).is_err());
}
