// Generated from journal/spec/Landing.lean.
/// Identity and CI checks are separated so translated sample products remain bounded.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn head_matches(reported: &str, head: &Option<String>) -> bool {
    *head == *(&Some(reported.to_owned()))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn current_test(head: &Option<String>, base: &Option<String>, tested_head: &Option<String>, tested_base: &Option<String>, tested_merge: &Option<String>) -> bool {
    (((head.is_some() && base.is_some()) && tested_merge.is_some()) && (*tested_head == *head)) && (*tested_base == *base)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn merge_proven(ci: &Option<String>, head: &Option<String>, tested_head: &Option<String>, tested_base: &Option<String>, tested_merge: &Option<String>, merged_commit: &Option<String>) -> bool {
    merged_commit.is_none() || (((((*ci == *(&Some("success".to_owned()))) && head.is_some()) && (*tested_head == *head)) && tested_base.is_some()) && (*tested_merge == *merged_commit))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn ci_failure(conflict: bool, current: bool, ci: &Option<String>) -> bool {
    conflict || (current && (*ci == *(&Some("failure".to_owned()))))
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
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
    Update,
    Install,
    Done,
}

/// SHA rounds are eligible only when a successful update recorded the same head and base
/// as the current observation. CI is attributed to that recorded head by the adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaFacts {
    pub present: bool,
    pub merged: bool,
    pub installed: bool,
    pub merging: bool,
    pub update_rejected: bool,
    pub conflict: bool,
    pub updated: bool,
    pub updating: bool,
    pub current: bool,
    pub ci: Option<String>,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn sha_action(f: &ShaFacts) -> Action {
    if !f.present {
        Action::Open
    } else if f.merged {
        if f.installed {
            Action::Done
        } else {
            Action::Install
        }
    } else if f.merging {
        Action::Wait
    } else if f.update_rejected || f.conflict {
        Action::Retry
    } else if f.updating {
        Action::Wait
    } else if !f.updated || !f.current {
        Action::Update
    } else if (*(&f.ci) == *(&Some("failure".to_owned()))) || (*(&f.ci) == *(&Some("cancelled".to_owned()))) {
        Action::Retry
    } else if *(&f.ci) == *(&Some("success".to_owned())) {
        Action::Merge
    } else {
        Action::Wait
    }
}

/// Queue policy qualification is an observation of the protected remote configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueFacts {
    pub present: bool,
    pub policy: bool,
    pub matching: bool,
    pub attempted: bool,
    pub merged: bool,
    pub verified: bool,
    pub installed: bool,
}

/// CI facts refer to the observed current base and the exact report head.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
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

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn queue_action(f: &QueueFacts, state: &Option<String>) -> Action {
    if !f.present {
        if f.attempted {
            Action::Wait
        } else {
            Action::Open
        }
    } else if !f.policy || !f.matching {
        Action::Wait
    } else if *state == *(&Some("unqueued".to_owned())) {
        if f.attempted {
            Action::Wait
        } else {
            Action::Enqueue
        }
    } else if *state == *(&Some("failed".to_owned())) {
        Action::Retry
    } else if ((*state == *(&Some("merged".to_owned()))) && f.merged) && f.verified {
        if f.installed {
            Action::Done
        } else {
            Action::Install
        }
    } else {
        Action::Wait
    }
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn queue_unprotected(state: &Option<String>, attempted: bool, fenced: bool, conflict: bool) -> bool {
    ((((*state == *(&Some("queued".to_owned()))) || (*state == *(&Some("merged".to_owned())))) || (*state == *(&Some("failed".to_owned())))) && (!attempted || !fenced)) && !((((*state == *(&Some("failed".to_owned()))) && conflict) && !attempted) && !fenced)
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing, clippy::useless_vec)]
pub fn release_fence(queue: bool, merged: bool, a: Action) -> bool {
    ((a == Action::Done) || (a == Action::Retry)) || (((a == Action::Wait) && !queue) && !merged)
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
            "Update" => Self::Update,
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
            Self::Update => serde_json::json!(["Update"]),
            Self::Install => serde_json::json!(["Install"]),
            Self::Done => serde_json::json!(["Done"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for ShaFacts {
    fn read(value: &serde_json::Value) -> Self {
        Self { present: crate::test_lean::Case::read(&value[0]), merged: crate::test_lean::Case::read(&value[1]), installed: crate::test_lean::Case::read(&value[2]), merging: crate::test_lean::Case::read(&value[3]), update_rejected: crate::test_lean::Case::read(&value[4]), conflict: crate::test_lean::Case::read(&value[5]), updated: crate::test_lean::Case::read(&value[6]), updating: crate::test_lean::Case::read(&value[7]), current: crate::test_lean::Case::read(&value[8]), ci: crate::test_lean::Case::read(&value[9]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.present), crate::test_lean::Case::show(&self.merged), crate::test_lean::Case::show(&self.installed), crate::test_lean::Case::show(&self.merging), crate::test_lean::Case::show(&self.update_rejected), crate::test_lean::Case::show(&self.conflict), crate::test_lean::Case::show(&self.updated), crate::test_lean::Case::show(&self.updating), crate::test_lean::Case::show(&self.current), crate::test_lean::Case::show(&self.ci)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for QueueFacts {
    fn read(value: &serde_json::Value) -> Self {
        Self { present: crate::test_lean::Case::read(&value[0]), policy: crate::test_lean::Case::read(&value[1]), matching: crate::test_lean::Case::read(&value[2]), attempted: crate::test_lean::Case::read(&value[3]), merged: crate::test_lean::Case::read(&value[4]), verified: crate::test_lean::Case::read(&value[5]), installed: crate::test_lean::Case::read(&value[6]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.present), crate::test_lean::Case::show(&self.policy), crate::test_lean::Case::show(&self.matching), crate::test_lean::Case::show(&self.attempted), crate::test_lean::Case::show(&self.merged), crate::test_lean::Case::show(&self.verified), crate::test_lean::Case::show(&self.installed)])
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
        "sha_action" => sha_action(&<ShaFacts>::read(&args[0])).show(),
        "action" => action(&<Facts>::read(&args[0])).show(),
        "queue_action" => queue_action(&<QueueFacts>::read(&args[0]), &<Option<String>>::read(&args[1])).show(),
        "queue_unprotected" => queue_unprotected(&<Option<String>>::read(&args[0]), Case::read(&args[1]), Case::read(&args[2]), Case::read(&args[3])).show(),
        "release_fence" => release_fence(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        _ => return None,
    })
}
