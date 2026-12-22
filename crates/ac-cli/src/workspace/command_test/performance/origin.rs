use super::{check_bad_origin, check_saved_validation_retry};

#[test]
fn installed_regression_bad_origin_then_corrected() {
    check_bad_origin(false, false);
}

#[test]
fn installed_regression_bad_origin_after_a_legacy_opening_then_corrected() {
    check_bad_origin(true, false);
}

#[test]
fn installed_regression_bad_origin_behind_a_backlog_then_corrected() {
    check_bad_origin(true, true);
}

#[test]
fn installed_regression_saved_retry_resumes() {
    check_saved_validation_retry(0);
}

#[test]
fn installed_regression_saved_retry_and_overflow_resume() {
    check_saved_validation_retry(1);
}

#[test]
fn installed_regression_saved_retry_and_overflow_without_origin_resume() {
    check_saved_validation_retry(2);
}
