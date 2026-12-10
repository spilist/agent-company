// Generated from journal/spec/Landing.lean.
/// One observation of a report's pull request. A matching observation ties its head to the
/// reported commit. A tested observation ties successful CI to that head and the current base.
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
    Install,
    Done,
}

/// Never merge unknown, stale, or failed CI; installation follows a confirmed merge.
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
            Self::Install => serde_json::json!(["Install"]),
            Self::Done => serde_json::json!(["Done"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "action" => action(&<Facts>::read(&args[0])).show(),
        _ => return None,
    })
}
