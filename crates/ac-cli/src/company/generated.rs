// Generated from company/spec/Contract.lean.
pub fn visible(selected: &[String], source: &str, target: &str) -> bool {
    selected.iter().any(|id| id == source) && selected.iter().any(|id| id == target)
}
