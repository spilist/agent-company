// Generated from journal/spec/Landing.lean.
/// Identity and CI checks are separated so translated sample products remain bounded.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn head_matches(reported: &str, head: &Option<String>) -> bool {
    *head == *(&Some(reported.to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn current_test(head: &Option<String>, base: &Option<String>, tested_head: &Option<String>, tested_base: &Option<String>, tested_merge: &Option<String>) -> bool {
    (((!(*head == *(&None)) && !(*base == *(&None))) && !(*tested_merge == *(&None))) && (*tested_head == *head)) && (*tested_base == *base)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn merge_proven(ci: &Option<String>, head: &Option<String>, tested_head: &Option<String>, tested_base: &Option<String>, tested_merge: &Option<String>, merged_commit: &Option<String>) -> bool {
    (*merged_commit == *(&None)) || (((((*ci == *(&Some("success".to_owned()))) && !(*head == *(&None))) && (*tested_head == *head)) && !(*tested_base == *(&None))) && (*tested_merge == *merged_commit))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn ci_failure(conflict: bool, current: bool, ci: &Option<String>) -> bool {
    conflict || (current && (*ci == *(&Some("failure".to_owned()))))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn ci_success(current: bool, ci: &Option<String>) -> bool {
    current && (*ci == *(&Some("success".to_owned())))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub present: bool,
    pub matching: bool,
    pub failed: bool,
    pub tested: bool,
    pub merged: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Open,
    Wait,
    Retry,
    Merge,
    Enqueue,
    Install,
    Done,
}

/// CI facts refer to the observed current base and the exact report head.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn action(f: &Facts) -> Action {
    if !f.present {
        Action::Open
    } else if !f.matching {
        Action::Wait
    } else if f.merged {
        if f.installed {
            Action::Done
        } else {
            Action::Install
        }
    } else if f.failed {
        Action::Retry
    } else if f.tested {
        Action::Merge
    } else {
        Action::Wait
    }
}

/// Queue policy qualification is an observation of the protected remote configuration.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn queue_action(present: bool, policy: bool, matching: bool, attempted: bool, state: &Option<String>, merged: bool, verified: bool, installed: bool) -> Action {
    if !present {
        if attempted {
            Action::Wait
        } else {
            Action::Open
        }
    } else if !policy || !matching {
        Action::Wait
    } else if *state == *(&Some("unqueued".to_owned())) {
        if attempted {
            Action::Wait
        } else {
            Action::Enqueue
        }
    } else if *state == *(&Some("failed".to_owned())) {
        Action::Retry
    } else if ((*state == *(&Some("merged".to_owned()))) && merged) && verified {
        if installed {
            Action::Done
        } else {
            Action::Install
        }
    } else {
        Action::Wait
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn queue_unprotected(state: &Option<String>, attempted: bool, fenced: bool, conflict: bool) -> bool {
    ((((*state == *(&Some("queued".to_owned()))) || (*state == *(&Some("merged".to_owned())))) || (*state == *(&Some("failed".to_owned())))) && (!attempted || !fenced)) && !((((*state == *(&Some("failed".to_owned()))) && conflict) && !attempted) && !fenced)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn release_fence(queue: bool, merged: bool, a: Action) -> bool {
    ((a == Action::Done) || (a == Action::Retry)) || (((a == Action::Wait) && !queue) && !merged)
}

/// The transport supplies raw policy values; missing or malformed fields never qualify.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn queue_settings(grouping: &Option<String>, method: &Option<String>, min_entries: Option<u64>, max_entries: Option<u64>) -> bool {
    (((*grouping == *(&Some("ALLGREEN".to_owned()))) && (*method == *(&Some("MERGE".to_owned())))) && (min_entries == Some(1))) && (max_entries == Some(1))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn qualified_policy(valid: bool, queue_count: u64, active: bool, no_bypass: bool, settings: bool, required: bool) -> bool {
    ((((valid && (queue_count == 1)) && active) && no_bypass) && settings) && required
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn context_valid(context: &str) -> bool {
    !(*context == *(&"".to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn matches_check(required_context: &str, required_app: Option<u64>, context: &str, app: Option<u64>) -> bool {
    (*required_context == *context) && ((required_app == None) || (required_app == app))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn successful_check(legacy: bool, state: &Option<String>, conclusion: &Option<String>) -> bool {
    if legacy {
        *state == *(&Some("success".to_owned()))
    } else {
        (*state == *(&Some("completed".to_owned()))) && (*conclusion == *(&Some("success".to_owned())))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowResult {
    Unrelated,
    Passed,
    Failed,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn row_result(matched: bool, success: bool) -> RowResult {
    if !matched {
        RowResult::Unrelated
    } else if success {
        RowResult::Passed
    } else {
        RowResult::Failed
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn required_check_passes(rows: &[RowResult]) -> bool {
    !rows.iter().all(|&row| !(row == RowResult::Passed)) && rows.iter().all(|&row_1| !(row_1 == RowResult::Failed))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn all_checks_pass(checks: &[bool]) -> bool {
    !checks.is_empty() && checks.iter().all(|&ok| ok)
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { present: crate::test_lean::Case::read(&value[0]), matching: crate::test_lean::Case::read(&value[1]), failed: crate::test_lean::Case::read(&value[2]), tested: crate::test_lean::Case::read(&value[3]), merged: crate::test_lean::Case::read(&value[4]), installed: crate::test_lean::Case::read(&value[5]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.present), crate::test_lean::Case::show(&self.matching), crate::test_lean::Case::show(&self.failed), crate::test_lean::Case::show(&self.tested), crate::test_lean::Case::show(&self.merged), crate::test_lean::Case::show(&self.installed)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Action {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Open" => Self::Open,
            "Wait" => Self::Wait,
            "Retry" => Self::Retry,
            "Merge" => Self::Merge,
            "Enqueue" => Self::Enqueue,
            "Install" => Self::Install,
            "Done" => Self::Done,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Open => serde_json::json!(["Open"]),
            Self::Wait => serde_json::json!(["Wait"]),
            Self::Retry => serde_json::json!(["Retry"]),
            Self::Merge => serde_json::json!(["Merge"]),
            Self::Enqueue => serde_json::json!(["Enqueue"]),
            Self::Install => serde_json::json!(["Install"]),
            Self::Done => serde_json::json!(["Done"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for RowResult {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Unrelated" => Self::Unrelated,
            "Passed" => Self::Passed,
            "Failed" => Self::Failed,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Unrelated => serde_json::json!(["Unrelated"]),
            Self::Passed => serde_json::json!(["Passed"]),
            Self::Failed => serde_json::json!(["Failed"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "head_matches" => head_matches(&<String>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "current_test" => current_test(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1]), &<Option<String>>::read(&args[2]), &<Option<String>>::read(&args[3]), &<Option<String>>::read(&args[4])).show(),
        "merge_proven" => merge_proven(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1]), &<Option<String>>::read(&args[2]), &<Option<String>>::read(&args[3]), &<Option<String>>::read(&args[4]), &<Option<String>>::read(&args[5])).show(),
        "ci_failure" => ci_failure(Case::read(&args[0]), Case::read(&args[1]), &<Option<String>>::read(&args[2])).show(),
        "ci_success" => ci_success(Case::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "action" => action(&<Facts>::read(&args[0])).show(),
        "queue_action" => queue_action(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), &<Option<String>>::read(&args[4]), Case::read(&args[5]), Case::read(&args[6]), Case::read(&args[7])).show(),
        "queue_unprotected" => queue_unprotected(&<Option<String>>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "release_fence" => release_fence(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "queue_settings" => queue_settings(&<Option<String>>::read(&args[0]), &<Option<String>>::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "qualified_policy" => qualified_policy(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3]), Case::read(&args[4]), Case::read(&args[5])).show(),
        "context_valid" => context_valid(&<String>::read(&args[0])).show(),
        "matches_check" => matches_check(&<String>::read(&args[0]), Case::read(&args[1]), &<String>::read(&args[2]), Case::read(&args[3])).show(),
        "successful_check" => successful_check(Case::read(&args[0]), &<Option<String>>::read(&args[1]), &<Option<String>>::read(&args[2])).show(),
        "row_result" => row_result(Case::read(&args[0]), Case::read(&args[1])).show(),
        "required_check_passes" => required_check_passes(&<Vec<RowResult>>::read(&args[0])).show(),
        "all_checks_pass" => all_checks_pass(&<Vec<bool>>::read(&args[0])).show(),
        _ => return None,
    })
}
