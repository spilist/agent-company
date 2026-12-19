use super::Binding;

impl Binding {
    pub fn free_exhausted_today(&self, _now_ms: u64) -> bool {
        false
    }
}
