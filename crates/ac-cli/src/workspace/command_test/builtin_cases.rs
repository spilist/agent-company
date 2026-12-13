use super::builtin_provider_flow;

#[test]
fn builtin_provider_merges_exact_sha_and_installs() {
    builtin_provider_flow(0);
}
#[test]
fn builtin_ci_failure_restarts_and_takes_the_same_reported_work() {
    builtin_provider_flow(1);
}
#[test]
fn changed_head_waits_without_merge() {
    builtin_provider_flow(2);
}
#[test]
fn builtin_cancelled_ci_reruns_once_and_installs() {
    builtin_provider_flow(3);
}
#[test]
fn builtin_red_main_freezes_merge_and_shows_on_board() {
    builtin_provider_flow(4);
}
#[test]
fn builtin_conflict_restarts_the_same_reported_work() {
    builtin_provider_flow(5);
}
#[test]
fn builtin_rejected_merge_restarts_the_same_reported_work() {
    builtin_provider_flow(6);
}
#[test]
fn changed_head_during_merge_waits_without_merge() {
    builtin_provider_flow(7);
}
#[test]
fn builtin_reviewer_blocker_restarts_the_reported_work() {
    builtin_provider_flow(8);
}
#[test]
fn builtin_reviewer_unavailable_waits_without_merge() {
    builtin_provider_flow(9);
}
#[test]
fn builtin_reviewer_invalid_output_waits_without_merge() {
    builtin_provider_flow(10);
}
#[test]
fn builtin_external_blocker_blocks_merge() {
    builtin_provider_flow(11);
}
#[test]
fn builtin_external_missing_waits_without_merge() {
    builtin_provider_flow(12);
}
