#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_reusable(latest_green: bool, same_tree: bool) -> bool {
    latest_green && same_tree
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_skip(push: bool, verified: bool) -> bool {
    push && verified
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_inspect(pull: bool, run: bool, skip: bool) -> bool {
    (pull && run) || skip
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_run(draft: bool, skip: bool) -> bool {
    !draft && !skip
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_seed(skip: bool, changed_or_unknown: bool) -> bool {
    skip && changed_or_unknown
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn docs_only(pull: bool, run: bool, known: bool, nonempty: bool, plain: bool) -> bool {
    (((pull && run) && known) && nonempty) && plain
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn job_passes(run: bool, docs_profile: bool, docs_job: bool, success: bool, skipped: bool) -> bool {
    success || (skipped && (!run || (docs_profile && !docs_job)))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn dashboard_fits(compressed: u64) -> bool {
    (0 < compressed) && (compressed <= 102400)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn browser_workers() -> u64 {
    4
}

/// Zero keeps the suites serial. Count harness workers, not OS processes.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn parallel_rust(cpus: u64) -> u64 {
    if cpus < 10 {
        0
    } else if cpus < 16 {
        cpus.saturating_sub(browser_workers())
    } else {
        12
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn overlap_suites(explicit_threads: bool, threads: u64) -> bool {
    !explicit_threads && (0 < threads)
}

/// Reuse a passing local verification only for the same clean tree and environment, unless forced.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn verify_reuse(same_tree: bool, environment_clean: bool, clean: bool, not_forced: bool) -> bool {
    ((same_tree && environment_clean) && clean) && not_forced
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn prune_cache(main: bool, lean: bool, verify: bool, closed_pull: bool, newer: u64) -> bool {
    closed_pull || (main && ((lean && (2 <= newer)) || (verify && (1 <= newer))))
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "ci_reusable" => ci_reusable(Case::read(&args[0]), Case::read(&args[1])).show(),
        "ci_skip" => ci_skip(Case::read(&args[0]), Case::read(&args[1])).show(),
        "ci_inspect" => ci_inspect(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "ci_run" => ci_run(Case::read(&args[0]), Case::read(&args[1])).show(),
        "ci_seed" => ci_seed(Case::read(&args[0]), Case::read(&args[1])).show(),
        "docs_only" => docs_only(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "job_passes" => job_passes(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        "dashboard_fits" => dashboard_fits(Case::read(&args[0])).show(),
        "browser_workers" => browser_workers().show(),
        "parallel_rust" => parallel_rust(Case::read(&args[0])).show(),
        "overlap_suites" => overlap_suites(Case::read(&args[0]), Case::read(&args[1])).show(),
        "verify_reuse" => verify_reuse(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "prune_cache" => prune_cache(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4])).show(),
        _ => return None,
    })
}
