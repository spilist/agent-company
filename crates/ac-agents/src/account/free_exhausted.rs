use super::Binding;

impl Binding {
    /// The shared database's historical 429s have no verified login provenance.
    /// Keep exhaustion unknown until the running session observes its own limit.
    pub fn free_exhausted_today(&self, _now_ms: u64) -> bool {
        false
    }
}
